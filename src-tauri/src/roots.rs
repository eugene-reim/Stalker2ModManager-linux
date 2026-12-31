//! Shared fixed root mapping between virtual game-relative paths and physical root paths.
//!
//! Physical consumers:
//! - root-layout mod library: `mods/<name>/<root>/<rel>`
//! - Overwrite and VFS upper storage: `<data>/overwrite/<root>/<rel>`
//!
//! Virtual logical paths stay game-relative (for example
//! `Stalker2/Content/Paks/~mods/Foo.pak`).

use crate::tr;
use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Root folder name -> virtual game-relative prefix. `GameRoot` uses the empty
/// prefix and therefore matches everything not owned by a longer prefix.
pub const ROOT_TABLE: [(&str, &str); 3] = [
    ("~mods", "Stalker2/Content/Paks/~mods"),
    ("Win64", "Stalker2/Binaries/Win64"),
    ("GameRoot", ""),
];

/// Hidden layout version marker stored at the Overwrite root.
pub const OVERWRITE_LAYOUT_MARKER: &str = ".s2mm-layout";
/// Current Overwrite physical layout version.
pub const OVERWRITE_LAYOUT_VERSION: &str = "v2";

/// Result of [`migrate_overwrite`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverwriteMigration {
    /// The current layout marker was already present.
    Current,
    /// The Overwrite directory was empty or missing; a current marker was written.
    Initialized,
    /// Old full-game-relative entries were migrated to root-keyed storage.
    Migrated { files: usize },
}

pub(crate) fn validate_relative(path: &str) -> Result<Vec<String>> {
    if path.is_empty() {
        bail!("Path must not be empty");
    }
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        bail!("Path must be relative: {path}");
    }
    if normalized.contains('\0') {
        bail!("Path contains an invalid NUL character");
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() {
            bail!("Path contains an empty component: {path}");
        }
        if part == "." || part == ".." {
            bail!("Path contains an invalid component: {path}");
        }
        if part.contains(':') {
            bail!("Path contains a drive prefix: {path}");
        }
        if part.to_ascii_lowercase().starts_with(".s2mm-") {
            bail!("Path contains a reserved internal component: {path}");
        }
        parts.push(part.to_string());
    }
    Ok(parts)
}

/// Converts a full game-relative virtual path to `<root>/<rel>` using the
/// longest matching virtual prefix. Prefix comparison is case-insensitive while
/// the relative path keeps its original casing.
pub fn virtual_to_root_path(virtual_rel: &str) -> Result<String> {
    let parts = validate_relative(virtual_rel)?;
    let mut best: Option<(usize, &str)> = None;
    for (root, prefix) in ROOT_TABLE {
        if prefix.is_empty() {
            continue;
        }
        let prefix_parts: Vec<&str> = prefix.split('/').collect();
        let matches = parts.len() >= prefix_parts.len()
            && parts
                .iter()
                .zip(prefix_parts.iter())
                .all(|(left, right)| left.eq_ignore_ascii_case(right));
        if !matches {
            continue;
        }
        if parts.len() == prefix_parts.len() {
            bail!("Virtual path points at root {root} without a relative path: {virtual_rel}");
        }
        if best
            .map(|(len, _)| prefix_parts.len() > len)
            .unwrap_or(true)
        {
            best = Some((prefix_parts.len(), root));
        }
    }
    if let Some((len, root)) = best {
        return Ok(format!("{root}/{}", parts[len..].join("/")));
    }
    let game_root = ROOT_TABLE
        .iter()
        .find(|(_, prefix)| prefix.is_empty())
        .map(|(root, _)| *root)
        .ok_or_else(|| anyhow::anyhow!("Missing GameRoot mapping"))?;
    Ok(format!("{game_root}/{}", parts.join("/")))
}

/// Inverse of [`virtual_to_root_path`]: validates the root folder and maps
/// `<root>/<rel>` back to a full game-relative virtual path.
pub fn root_path_to_virtual(root_rel: &str) -> Result<String> {
    let parts = validate_relative(root_rel)?;
    let root_part = &parts[0];
    let Some((_, prefix)) = ROOT_TABLE
        .iter()
        .find(|(root, _)| root.eq_ignore_ascii_case(root_part))
    else {
        bail!("Unknown root folder “{root_part}” in {root_rel}");
    };
    if parts.len() < 2 {
        bail!("Root path has no relative path: {root_rel}");
    }
    let rest = parts[1..].join("/");
    if prefix.is_empty() {
        Ok(rest)
    } else {
        Ok(format!("{prefix}/{rest}"))
    }
}

/// Serializes the mapping for the VFS environment (`virtual_prefix=physical_prefix`).
pub fn env_mapping() -> String {
    ROOT_TABLE
        .iter()
        .map(|(root, prefix)| format!("{prefix}={root}"))
        .collect::<Vec<_>>()
        .join("|")
}

/// Storage path relative to Overwrite for a virtual game-relative path.
pub fn overwrite_rel(virtual_rel: &str) -> Result<String> {
    virtual_to_root_path(virtual_rel)
}

/// Virtual game-relative path for a storage path relative to Overwrite.
pub fn overwrite_virtual(physical_rel: &str) -> Result<String> {
    root_path_to_virtual(physical_rel)
}

/// Absolute storage path under `overwrite` for a virtual game-relative path.
pub fn overwrite_path(overwrite: &Path, virtual_rel: &str) -> Result<PathBuf> {
    Ok(overwrite.join(overwrite_rel(virtual_rel)?))
}

/// Like [`overwrite_rel`] but also resolves an exact virtual root directory
/// (for example `Stalker2/Content/Paks/~mods`) to its root folder name.
pub fn virtual_dir_root_path(virtual_rel: &str) -> Result<String> {
    let parts = validate_relative(virtual_rel)?;
    for (root, prefix) in ROOT_TABLE {
        if prefix.is_empty() {
            continue;
        }
        let prefix_parts: Vec<&str> = prefix.split('/').collect();
        if parts.len() == prefix_parts.len()
            && parts
                .iter()
                .zip(prefix_parts.iter())
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
        {
            return Ok(root.to_string());
        }
    }
    virtual_to_root_path(virtual_rel)
}

fn strip_prefix_ci(value: &str, prefix: &str) -> Option<String> {
    let mut rest = value;
    for part in prefix.split('/') {
        if rest.len() < part.len()
            || !rest.as_bytes()[..part.len()].eq_ignore_ascii_case(part.as_bytes())
        {
            return None;
        }
        let tail = &rest[part.len()..];
        if part.is_empty() {
            continue;
        }
        if tail.is_empty() {
            return Some(String::new());
        }
        if !tail.starts_with('/') {
            return None;
        }
        rest = &tail[1..];
    }
    Some(rest.to_string())
}

fn old_overwrite_rel(old_rel: &str) -> String {
    for (root, prefix) in ROOT_TABLE {
        if prefix.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(old_rel, prefix) {
            if rest.is_empty() {
                return root.to_string();
            }
            return format!("{root}/{rest}");
        }
    }
    format!("GameRoot/{old_rel}")
}

fn validate_storage_rel(rel: &str, allow_root_folder: bool) -> Result<()> {
    if rel.is_empty() {
        bail!("Path must not be empty");
    }
    let normalized = rel.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains('\0') {
        bail!("Path must be relative: {rel}");
    }
    let parts: Vec<&str> = normalized.split('/').collect();
    if allow_root_folder
        && parts.len() == 1
        && ROOT_TABLE
            .iter()
            .any(|(root, _)| root.eq_ignore_ascii_case(parts[0]))
    {
        return Ok(());
    }
    for part in parts {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            bail!("Path contains an invalid component: {rel}");
        }
        if part.to_ascii_lowercase().starts_with(".s2mm-") {
            bail!("Path contains a reserved internal component: {rel}");
        }
    }
    Ok(())
}

fn is_internal_component(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(".s2mm-")
}

fn marker_path(overwrite: &Path) -> PathBuf {
    overwrite.join(OVERWRITE_LAYOUT_MARKER)
}

fn write_layout_marker(overwrite: &Path) -> Result<()> {
    let marker = marker_path(overwrite);
    let tmp = overwrite.join(format!("{OVERWRITE_LAYOUT_MARKER}.tmp"));
    let result = (|| -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .with_context(|| {
                tr!(
                    "Writing Overwrite layout marker {}",
                    "Запись маркера раскладки Overwrite {}",
                    marker.display()
                )
            })?;
        file.write_all(format!("{OVERWRITE_LAYOUT_VERSION}\n").as_bytes())
            .with_context(|| {
                tr!(
                    "Writing Overwrite layout marker {}",
                    "Запись маркера раскладки Overwrite {}",
                    marker.display()
                )
            })?;
        file.sync_all().with_context(|| {
            tr!(
                "Writing Overwrite layout marker {}",
                "Запись маркера раскладки Overwrite {}",
                marker.display()
            )
        })?;
        drop(file);
        fs::rename(&tmp, &marker).with_context(|| {
            tr!(
                "Writing Overwrite layout marker {}",
                "Запись маркера раскладки Overwrite {}",
                marker.display()
            )
        })?;
        if let Ok(dir) = fs::File::open(overwrite) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// True when the Overwrite root has at least one top-level root-layout folder.
pub fn overwrite_is_root_keyed(overwrite: &Path) -> bool {
    let Ok(entries) = fs::read_dir(overwrite) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_internal_component(&name) {
            return false;
        }
        ROOT_TABLE
            .iter()
            .any(|(root, _)| root.eq_ignore_ascii_case(&name))
            && fs::metadata(entry.path())
                .map(|meta| meta.is_dir())
                .unwrap_or(false)
    })
}

fn legacy_empty_dir_tree(path: &Path) -> Result<bool> {
    let meta = fs::symlink_metadata(path)
        .with_context(|| tr!("Reading Overwrite path {}", "Чтение пути Overwrite {}", path.display()))?;
    if !meta.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(path)
        .with_context(|| tr!("Scanning Overwrite {}", "Сканирование Overwrite {}", path.display()))?
    {
        let entry = entry?;
        if is_internal_component(&entry.file_name().to_string_lossy()) {
            return Ok(false);
        }
        if !legacy_empty_dir_tree(&entry.path())? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn remove_empty_dir_tree(path: &Path) -> Result<()> {
    for entry in fs::read_dir(path)
        .with_context(|| tr!("Scanning Overwrite {}", "Сканирование Overwrite {}", path.display()))?
    {
        let entry = entry?;
        remove_empty_dir_tree(&entry.path())?;
    }
    fs::remove_dir(path).with_context(|| {
        tr!(
            "Removing empty legacy Overwrite directory {}",
            "Удаление пустой старой папки Overwrite {}",
            path.display()
        )
    })
}

fn ensure_dir(path: &Path, created: &mut Vec<PathBuf>) -> Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    let mut missing = Vec::new();
    let mut current = path;
    while !current.exists() {
        missing.push(current.to_path_buf());
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent;
    }
    if current.exists() && !current.is_dir() {
        bail!(tr!(
            "Overwrite layout migration collision: {} exists and is not a directory",
            "Конфликт миграции раскладки Overwrite: {} существует и не является папкой",
            current.display()
        ));
    }
    for dir in missing.into_iter().rev() {
        fs::create_dir(&dir).with_context(|| {
            tr!(
                "Creating Overwrite directory {}",
                "Создание папки Overwrite {}",
                dir.display()
            )
        })?;
        created.push(dir);
    }
    Ok(())
}

struct PlannedMove {
    source: PathBuf,
    target: PathBuf,
    source_rel: String,
    target_rel: String,
}

/// Migrates a pre-v2 Overwrite directory (full game-relative paths) to the
/// root-keyed layout. The operation is all-or-nothing on detected collisions;
/// a current `.s2mm-layout` marker makes it a no-op.
pub fn migrate_overwrite(overwrite: &Path) -> Result<OverwriteMigration> {
    let marker = marker_path(overwrite);
    if overwrite.exists() {
        if marker.exists() {
            let raw = fs::read_to_string(&marker).with_context(|| {
                tr!(
                    "Reading Overwrite layout marker {}",
                    "Чтение маркера раскладки Overwrite {}",
                    marker.display()
                )
            })?;
            let version = raw.trim();
            if version == OVERWRITE_LAYOUT_VERSION || version == "2" {
                return Ok(OverwriteMigration::Current);
            }
            bail!(tr!(
                "Unsupported Overwrite layout version “{}” in {}",
                "Неподдерживаемая версия раскладки Overwrite «{}» в {}",
                if version.is_empty() {
                    "<empty>"
                } else {
                    version
                },
                marker.display()
            ));
        }
    } else {
        fs::create_dir_all(overwrite).with_context(|| {
            tr!(
                "Creating Overwrite folder {}",
                "Создание папки Overwrite {}",
                overwrite.display()
            )
        })?;
    }

    let mut root_folders = Vec::new();
    let mut top_level_legacy = Vec::new();
    for entry in fs::read_dir(overwrite).with_context(|| {
        tr!(
            "Scanning Overwrite {}",
            "Сканирование Overwrite {}",
            overwrite.display()
        )
    })? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if is_internal_component(&name) {
            continue;
        }
        let path = entry.path();
        let is_root_folder = ROOT_TABLE
            .iter()
            .any(|(root, _)| root.eq_ignore_ascii_case(&name))
            && fs::metadata(&path)
                .map(|meta| meta.is_dir())
                .unwrap_or(false);
        if is_root_folder {
            root_folders.push(name);
        } else {
            top_level_legacy.push(path);
        }
    }
    if !root_folders.is_empty() {
        if top_level_legacy.is_empty() {
            write_layout_marker(overwrite)?;
            return Ok(OverwriteMigration::Current);
        }
        let legacy_empty = top_level_legacy
            .iter()
            .map(|path| legacy_empty_dir_tree(path))
            .collect::<Result<Vec<bool>>>()?;
        if legacy_empty.iter().all(|empty| *empty) {
            for path in &top_level_legacy {
                remove_empty_dir_tree(path)?;
            }
            write_layout_marker(overwrite)?;
            return Ok(OverwriteMigration::Current);
        }
        let legacy_names: Vec<String> = top_level_legacy
            .iter()
            .map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .collect();
        bail!(tr!(
            "Overwrite layout migration collision: root layout folders and legacy entries coexist ({}). Move or remove the legacy entries before starting S2MM. No files were changed.",
            "Конфликт миграции раскладки Overwrite: папки корневой раскладки и старые записи сосуществуют ({}). Переместите или удалите старые записи перед запуском S2MM. Файлы не изменены.",
            legacy_names.join(", ")
        ));
    }

    let mut entries = Vec::new();
    let mut dirs = Vec::new();
    let mut has_file = BTreeSet::new();
    for item in walkdir::WalkDir::new(overwrite)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0 || !is_internal_component(&entry.file_name().to_string_lossy())
        })
    {
        let entry = item.with_context(|| {
            tr!(
                "Scanning Overwrite {}",
                "Сканирование Overwrite {}",
                overwrite.display()
            )
        })?;
        if entry.depth() == 0 {
            continue;
        }
        let rel = crate::util::rel_path(overwrite, entry.path()).replace('\\', "/");
        if entry.file_type().is_dir() {
            dirs.push((rel, entry.path().to_path_buf()));
        } else {
            has_file.insert(rel.clone());
            entries.push((rel, entry.path().to_path_buf()));
        }
    }
    let mut dirs_with_files = BTreeSet::new();
    for file in &has_file {
        let mut current = file.as_str();
        while let Some((parent, _)) = current.rsplit_once('/') {
            dirs_with_files.insert(parent.to_string());
            current = parent;
        }
    }

    let mut planned = Vec::new();
    let mut planned_dirs = Vec::new();
    let mut targets = BTreeSet::new();
    for (old_rel, source) in &entries {
        let target_rel = old_overwrite_rel(old_rel);
        validate_storage_rel(&target_rel, false).with_context(|| {
            tr!(
                "Cannot migrate Overwrite path {}: unsupported storage path {}",
                "Не удалось перенести путь Overwrite {}: неподдерживаемый путь хранения {}",
                old_rel,
                target_rel
            )
        })?;
        if !targets.insert(target_rel.to_ascii_lowercase()) {
            bail!(tr!(
                "Overwrite layout migration collision: {} and another entry both map to {}",
                "Конфликт миграции раскладки Overwrite: {} и другая запись указывают на {}",
                old_rel,
                target_rel
            ));
        }
        planned.push(PlannedMove {
            source: source.clone(),
            target: overwrite.join(&target_rel),
            source_rel: old_rel.clone(),
            target_rel,
        });
    }
    for (old_rel, _) in &dirs {
        if dirs_with_files.contains(old_rel) {
            continue;
        }
        let target_rel = old_overwrite_rel(old_rel);
        validate_storage_rel(&target_rel, true).with_context(|| {
            tr!(
                "Cannot migrate Overwrite directory {}: unsupported storage path {}",
                "Не удалось перенести папку Overwrite {}: неподдерживаемый путь хранения {}",
                old_rel,
                target_rel
            )
        })?;
        if targets.insert(target_rel.to_ascii_lowercase()) {
            planned_dirs.push((old_rel.clone(), overwrite.join(&target_rel), target_rel));
        }
    }

    // Preflight every target and ancestor before moving anything.
    for plan in &planned {
        if fs::symlink_metadata(&plan.target).is_ok() {
            bail!(
                tr!(
                    "Overwrite layout migration refused: target {} already exists for {}. No files were changed.",
                    "Миграция раскладки Overwrite отклонена: целевой путь {} уже существует для {}. Файлы не изменены.",
                    plan.target_rel,
                    plan.source_rel
                )
            );
        }
        check_target_ancestors(overwrite, &plan.target_rel, &plan.source_rel)?;
    }
    for (old_rel, target, target_rel) in &planned_dirs {
        match fs::symlink_metadata(target) {
            Ok(meta) => {
                let non_empty = meta.is_dir()
                    && fs::read_dir(target)
                        .map(|mut entries| entries.next().is_some())
                        .unwrap_or(true);
                if !meta.is_dir() || non_empty {
                    bail!(
                        tr!(
                            "Overwrite layout migration refused: non-empty target {} already exists for directory {}. No files were changed.",
                            "Миграция раскладки Overwrite отклонена: непустой целевой путь {} уже существует для папки {}. Файлы не изменены.",
                            target_rel,
                            old_rel
                        )
                    );
                }
            }
            Err(_) => check_target_ancestors(overwrite, target_rel, old_rel)?,
        }
    }

    if planned.is_empty() && planned_dirs.is_empty() {
        write_layout_marker(overwrite)?;
        return Ok(OverwriteMigration::Initialized);
    }

    apply_migration_plan(&planned, &planned_dirs, overwrite, &mut |source, target| {
        fs::rename(source, target)
    })?;

    let mut old_dirs: Vec<PathBuf> = dirs
        .iter()
        .map(|(_, path)| path.clone())
        .filter(|path| path != overwrite)
        .collect();
    old_dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in old_dirs {
        let _ = fs::remove_dir(&dir);
    }
    Ok(OverwriteMigration::Migrated {
        files: planned.len(),
    })
}


fn apply_migration_plan(
    planned: &[PlannedMove],
    planned_dirs: &[(String, PathBuf, String)],
    overwrite: &Path,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    let mut created = Vec::new();
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let applied = (|| -> Result<()> {
        for (_, target, _) in planned_dirs {
            ensure_dir(target, &mut created)?;
        }
        for plan in planned {
            if let Some(parent) = plan.target.parent() {
                ensure_dir(parent, &mut created)?;
            }
            rename(&plan.source, &plan.target).with_context(|| {
                tr!(
                    "Moving Overwrite file {} to {}",
                    "Перемещение файла Overwrite {} в {}",
                    plan.source_rel,
                    plan.target_rel
                )
            })?;
            moved.push((plan.source.clone(), plan.target.clone()));
        }
        write_layout_marker(overwrite)
    })();

    if let Err(error) = applied {
        let mut rollback_errors = Vec::new();
        for (source, target) in moved.into_iter().rev() {
            if let Err(rollback) = rename(&target, &source) {
                rollback_errors.push(format!(
                    "{} -> {}: {rollback}",
                    target.display(),
                    source.display()
                ));
            }
        }
        for dir in created.into_iter().rev() {
            let _ = fs::remove_dir(&dir);
        }
        if rollback_errors.is_empty() {
            return Err(error);
        }
        return Err(error.context(tr!(
            "Rolling back Overwrite migration failed: {}",
            "Откат миграции Overwrite не удался: {}",
            rollback_errors.join("; ")
        )));
    }
    Ok(())
}

fn check_target_ancestors(overwrite: &Path, target_rel: &str, source_rel: &str) -> Result<()> {
    let mut current = overwrite.to_path_buf();
    let parts: Vec<&str> = target_rel.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if !meta.is_dir() => {
                bail!(
                    tr!(
                        "Overwrite layout migration refused: {} for {} is not a directory. No files were changed.",
                        "Миграция раскладки Overwrite отклонена: {} для {} не является папкой. Файлы не изменены.",
                        current.display(),
                        source_rel
                    )
                );
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_virtual_root_to_physical_root_and_back() {
        for (virtual_path, root_path) in [
            (
                "Stalker2/Content/Paks/~mods/Sub/Mod_P.pak",
                "~mods/Sub/Mod_P.pak",
            ),
            (
                "Stalker2/Content/Paks/~mods/Sub/Mod.utoc",
                "~mods/Sub/Mod.utoc",
            ),
            (
                "Stalker2/Binaries/Win64/ue4ss/Mods/Example/Scripts/main.lua",
                "Win64/ue4ss/Mods/Example/Scripts/main.lua",
            ),
            ("Stalker2/Binaries/Win64/dwmapi.dll", "Win64/dwmapi.dll"),
            (
                "Stalker2/Content/GameLite/GameData.cfg",
                "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
            ),
            ("Custom/Readme.txt", "GameRoot/Custom/Readme.txt"),
        ] {
            assert_eq!(
                virtual_to_root_path(virtual_path).unwrap(),
                root_path,
                "virtual -> root for {virtual_path}"
            );
            assert_eq!(
                root_path_to_virtual(root_path).unwrap(),
                virtual_path,
                "root -> virtual for {root_path}"
            );
        }
        assert_eq!(
            virtual_to_root_path("Stalker2\\Content\\Paks\\~mods\\Sub\\Mod_P.pak").unwrap(),
            "~mods/Sub/Mod_P.pak"
        );
    }

    #[test]
    fn preserves_relative_casing_and_matches_prefix_case_insensitively() {
        assert_eq!(
            virtual_to_root_path("STALKER2/content/PAKS/~MODS/Sub/File.PAK").unwrap(),
            "~mods/Sub/File.PAK"
        );
        assert_eq!(
            virtual_to_root_path("stalker2/BINARIES/win64/Sub/Tool.DLL").unwrap(),
            "Win64/Sub/Tool.DLL"
        );
        assert_eq!(
            root_path_to_virtual("win64/Sub/Tool.DLL").unwrap(),
            "Stalker2/Binaries/Win64/Sub/Tool.DLL"
        );
        assert_eq!(
            root_path_to_virtual("~MODS/Sub/File.PAK").unwrap(),
            "Stalker2/Content/Paks/~mods/Sub/File.PAK"
        );
        assert_eq!(
            root_path_to_virtual("GAMEROOT/Stalker2/Content/GameLite/GameData.cfg").unwrap(),
            "Stalker2/Content/GameLite/GameData.cfg"
        );
    }

    #[test]
    fn non_colliding_prefixes_fall_back_to_game_root() {
        assert_eq!(
            virtual_to_root_path("Stalker2/Content/Paks/~modsExtra/Foo.pak").unwrap(),
            "GameRoot/Stalker2/Content/Paks/~modsExtra/Foo.pak"
        );
        assert_eq!(
            virtual_to_root_path("Stalker2/Binaries/Win64x/Foo.dll").unwrap(),
            "GameRoot/Stalker2/Binaries/Win64x/Foo.dll"
        );
        assert_eq!(
            virtual_to_root_path("Win64/Foo.dll").unwrap(),
            "GameRoot/Win64/Foo.dll"
        );
        assert!(root_path_to_virtual("~modsExtra/Foo.pak").is_err());
        assert!(root_path_to_virtual("Stalker2/Content/Paks/~mods/Foo.pak").is_err());
        assert!(root_path_to_virtual("Unknown/Foo.pak").is_err());
    }

    #[test]
    fn rejects_invalid_paths() {
        for invalid in [
            "",
            "/Stalker2/Foo.pak",
            "C:/Windows/Foo.pak",
            "Stalker2/../escape.pak",
            "Stalker2/Content/Paks/~mods/.s2mm-whiteout/Foo.pak",
            "Stalker2//Foo.pak",
            "Stalker2/Content/Paks/~mods",
            "Stalker2/Content/Paks/~mods/Foo.pak/",
        ] {
            assert!(
                virtual_to_root_path(invalid).is_err(),
                "virtual_to_root_path must reject {invalid:?}"
            );
        }
        for invalid in [
            "",
            "/~mods/Foo.pak",
            "~mods/../escape.pak",
            "~mods/.s2mm-layout",
            "~mods",
            "~mods/",
            "~mods/Foo.pak/",
            "~mods//Foo.pak",
            "~mods/.s2mm-whiteout/Foo.pak",
            "GameRoot",
        ] {
            assert!(
                root_path_to_virtual(invalid).is_err(),
                "root_path_to_virtual must reject {invalid:?}"
            );
        }
    }

    #[test]
    fn serializes_vfs_env_mapping() {
        assert_eq!(
            env_mapping(),
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
        );
    }

    fn temp_overwrite(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "s2mm-roots-{label}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write_file(path: &std::path::Path, content: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn overwrite_storage_helpers_use_the_root_layout() {
        for (virtual_path, storage) in [
            ("Stalker2/Content/Paks/~mods/Foo.pak", "~mods/Foo.pak"),
            (
                "Stalker2/Binaries/Win64/ue4ss/Mods/X/main.lua",
                "Win64/ue4ss/Mods/X/main.lua",
            ),
            (
                "Stalker2/Content/GameLite/GameData.cfg",
                "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
            ),
            ("Custom/Readme.txt", "GameRoot/Custom/Readme.txt"),
        ] {
            assert_eq!(overwrite_rel(virtual_path).unwrap(), storage);
            assert_eq!(overwrite_virtual(storage).unwrap(), virtual_path);
        }
        assert_eq!(
            virtual_dir_root_path("Stalker2/Content/Paks/~mods").unwrap(),
            "~mods"
        );
        assert_eq!(
            virtual_dir_root_path("Stalker2/Binaries/Win64").unwrap(),
            "Win64"
        );
        assert_eq!(
            virtual_dir_root_path("Stalker2/Content/Paks").unwrap(),
            "GameRoot/Stalker2/Content/Paks"
        );
        assert!(overwrite_rel("../escape").is_err());
        assert!(overwrite_virtual("Unknown/Foo.pak").is_err());
    }

    #[test]
    fn migrates_clean_old_overwrite_fixture_once() {
        let root = temp_overwrite("migrate");
        let files = [
            ("Stalker2/Content/Paks/~mods/Foo.pak", b"pak".as_slice()),
            (
                "Stalker2/Binaries/Win64/ue4ss/Mods/X/main.lua",
                b"lua".as_slice(),
            ),
            ("Stalker2/Content/GameLite/GameData.cfg", b"cfg".as_slice()),
            ("Custom/Readme.txt", b"readme".as_slice()),
        ];
        for (rel, bytes) in files {
            write_file(&root.join(rel), bytes);
        }
        write_file(&root.join(".s2mm-whiteout/Stalker2/Config/engine.ini"), b"");
        write_file(&root.join(".s2mm-reserved/state.txt"), b"meta");
        std::fs::create_dir_all(root.join("Stalker2/Empty")).unwrap();

        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Migrated { files: 4 }
        );
        for (storage, bytes) in [
            ("~mods/Foo.pak", b"pak".as_slice()),
            ("Win64/ue4ss/Mods/X/main.lua", b"lua".as_slice()),
            (
                "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
                b"cfg".as_slice(),
            ),
            ("GameRoot/Custom/Readme.txt", b"readme".as_slice()),
        ] {
            assert_eq!(
                std::fs::read(root.join(storage)).unwrap(),
                bytes,
                "migrated {storage}"
            );
        }
        assert!(root.join("GameRoot/Stalker2/Empty").is_dir());
        for old in [
            "Stalker2/Content/Paks/~mods/Foo.pak",
            "Stalker2/Binaries/Win64/ue4ss/Mods/X/main.lua",
            "Stalker2/Content/GameLite/GameData.cfg",
            "Custom/Readme.txt",
        ] {
            assert!(!root.join(old).exists(), "old path removed: {old}");
        }
        assert!(root
            .join(".s2mm-whiteout/Stalker2/Config/engine.ini")
            .is_file());
        assert_eq!(
            std::fs::read(root.join(".s2mm-reserved/state.txt")).unwrap(),
            b"meta"
        );
        let marker = root.join(OVERWRITE_LAYOUT_MARKER);
        assert!(marker.is_file());
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap().trim(),
            OVERWRITE_LAYOUT_VERSION
        );

        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Current
        );
        assert!(root.join("~mods/Foo.pak").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn initializes_empty_or_missing_overwrite_with_layout_marker() {
        let root = temp_overwrite("empty");
        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Initialized
        );
        assert!(root.join(OVERWRITE_LAYOUT_MARKER).is_file());
        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Current
        );

        let existing = temp_overwrite("existing-empty");
        std::fs::create_dir_all(&existing).unwrap();
        assert_eq!(
            migrate_overwrite(&existing).unwrap(),
            OverwriteMigration::Initialized
        );
        assert!(existing.join(OVERWRITE_LAYOUT_MARKER).is_file());
        assert_eq!(std::fs::read_dir(&existing).unwrap().count(), 1);
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&existing).unwrap();
    }

    #[test]
    fn migration_collision_refuses_without_losing_data() {
        let root = temp_overwrite("collision");
        let old = root.join("Stalker2/Content/Paks/~mods/Foo.pak");
        let old_other = root.join("Stalker2/Config/engine.ini");
        write_file(&old, b"old");
        write_file(&old_other, b"engine");
        write_file(&root.join("~mods/Foo.pak"), b"existing");

        let error = migrate_overwrite(&root).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("collision") && text.contains("Stalker2"),
            "collision error names the conflicting legacy entry: {text}"
        );
        assert_eq!(std::fs::read(&old).unwrap(), b"old");
        assert_eq!(std::fs::read(&old_other).unwrap(), b"engine");
        assert_eq!(
            std::fs::read(root.join("~mods/Foo.pak")).unwrap(),
            b"existing"
        );
        assert!(!root.join("GameRoot/Stalker2/Config/engine.ini").exists());
        assert!(!root.join(OVERWRITE_LAYOUT_MARKER).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn migration_rejects_unsupported_marker_version_without_changes() {
        let root = temp_overwrite("version");
        let old = root.join("Stalker2/Config/engine.ini");
        write_file(&old, b"engine");
        write_file(&root.join(OVERWRITE_LAYOUT_MARKER), b"v99\n");

        let error = migrate_overwrite(&root).unwrap_err();
        assert!(
            format!("{error:#}").contains("v99") || format!("{error:#}").contains("version"),
            "unsupported version error: {error:#}"
        );
        assert_eq!(std::fs::read(&old).unwrap(), b"engine");
        assert!(!root.join("GameRoot").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn migration_refuses_mixed_non_empty_directory_without_changes() {
        let root = temp_overwrite("dir-collision");
        write_file(&root.join("Stalker2/Empty/old.txt"), b"old");
        write_file(&root.join("GameRoot/Stalker2/Empty/keep.txt"), b"keep");

        let error = migrate_overwrite(&root).unwrap_err();
        assert!(
            format!("{error:#}").contains("collision"),
            "directory collision error: {error:#}"
        );
        assert_eq!(
            std::fs::read(root.join("Stalker2/Empty/old.txt")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(root.join("GameRoot/Stalker2/Empty/keep.txt")).unwrap(),
            b"keep"
        );
        assert!(!root.join(OVERWRITE_LAYOUT_MARKER).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn root_keyed_overwrite_without_marker_is_marked_without_moving_files() {
        let root = temp_overwrite("root-keyed-no-marker");
        for (storage, bytes) in [
            ("~mods/Foo.pak", b"pak".as_slice()),
            ("Win64/X.dll", b"dll".as_slice()),
            (
                "GameRoot/Stalker2/Config/engine.ini",
                b"cfg".as_slice(),
            ),
        ] {
            write_file(&root.join(storage), bytes);
        }
        assert!(!root.join(OVERWRITE_LAYOUT_MARKER).exists());
        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Current
        );
        assert_eq!(
            std::fs::read_to_string(root.join(OVERWRITE_LAYOUT_MARKER))
                .unwrap()
                .trim(),
            OVERWRITE_LAYOUT_VERSION
        );
        assert!(!root.join(".s2mm-layout.tmp").exists());
        for (storage, bytes) in [
            ("~mods/Foo.pak", b"pak".as_slice()),
            ("Win64/X.dll", b"dll".as_slice()),
            (
                "GameRoot/Stalker2/Config/engine.ini",
                b"cfg".as_slice(),
            ),
        ] {
            assert_eq!(std::fs::read(root.join(storage)).unwrap(), bytes);
        }
        assert!(!root.join("GameRoot/~mods").exists());
        assert!(!root.join("GameRoot/Win64").exists());
        assert!(!root.join("GameRoot/GameRoot").exists());
        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Current
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mixed_root_keyed_and_legacy_overwrite_is_refused() {
        let root = temp_overwrite("mixed-layout");
        write_file(&root.join("~mods/New.pak"), b"new");
        write_file(
            &root.join("Stalker2/Content/Paks/~mods/Old.pak"),
            b"old",
        );
        let error = migrate_overwrite(&root).unwrap_err();
        assert!(
            format!("{error:#}").contains("collision"),
            "mixed layout error: {error:#}"
        );
        assert_eq!(std::fs::read(root.join("~mods/New.pak")).unwrap(), b"new");
        assert_eq!(
            std::fs::read(root.join("Stalker2/Content/Paks/~mods/Old.pak")).unwrap(),
            b"old"
        );
        assert!(!root.join(OVERWRITE_LAYOUT_MARKER).exists());
        assert!(!root.join("GameRoot").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn interrupted_rekey_with_empty_legacy_dirs_finishes_marking() {
        let root = temp_overwrite("interrupted-rekey");
        write_file(&root.join("~mods/Foo.pak"), b"pak");
        std::fs::create_dir_all(root.join("Stalker2/Content/Paks/~mods")).unwrap();
        std::fs::create_dir_all(root.join("Custom/Empty")).unwrap();
        assert_eq!(
            migrate_overwrite(&root).unwrap(),
            OverwriteMigration::Current
        );
        assert!(root.join(OVERWRITE_LAYOUT_MARKER).is_file());
        assert_eq!(std::fs::read(root.join("~mods/Foo.pak")).unwrap(), b"pak");
        assert!(!root.join("Stalker2").exists());
        assert!(!root.join("Custom").exists());
        assert!(!root.join("GameRoot").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn migration_rollback_restores_moved_files_and_removes_created_dirs() {
        let root = temp_overwrite("rollback-ok");
        let source_a = root.join("Stalker2/A.pak");
        let source_b = root.join("Stalker2/B.dll");
        write_file(&source_a, b"a");
        write_file(&source_b, b"b");
        let planned = vec![
            PlannedMove {
                source: source_a.clone(),
                target: root.join("~mods/Nested/A.pak"),
                source_rel: "Stalker2/A.pak".into(),
                target_rel: "~mods/Nested/A.pak".into(),
            },
            PlannedMove {
                source: source_b.clone(),
                target: root.join("Win64/Nested/B.dll"),
                source_rel: "Stalker2/B.dll".into(),
                target_rel: "Win64/Nested/B.dll".into(),
            },
        ];
        let planned_dirs = vec![(
            "Stalker2/Nested".to_string(),
            root.join("~mods/Nested"),
            "~mods/Nested".to_string(),
        )];
        let mut calls = 0;
        let mut rename = |source: &Path, target: &Path| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("injected rename failure"));
            }
            std::fs::rename(source, target)
        };
        let error =
            apply_migration_plan(&planned, &planned_dirs, &root, &mut rename).unwrap_err();
        assert!(
            format!("{error:#}").contains("injected rename failure"),
            "rollback error: {error:#}"
        );
        assert_eq!(std::fs::read(&source_a).unwrap(), b"a");
        assert_eq!(std::fs::read(&source_b).unwrap(), b"b");
        assert!(!root.join("~mods").exists());
        assert!(!root.join("Win64").exists());
        assert!(!root.join(OVERWRITE_LAYOUT_MARKER).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn migration_rollback_reports_rollback_failures() {
        let root = temp_overwrite("rollback-fail");
        let source_a = root.join("Stalker2/A.pak");
        let source_b = root.join("Stalker2/B.dll");
        write_file(&source_a, b"a");
        write_file(&source_b, b"b");
        let planned = vec![
            PlannedMove {
                source: source_a.clone(),
                target: root.join("GameRoot/Stalker2/A.pak"),
                source_rel: "Stalker2/A.pak".into(),
                target_rel: "GameRoot/Stalker2/A.pak".into(),
            },
            PlannedMove {
                source: source_b.clone(),
                target: root.join("GameRoot/Stalker2/B.dll"),
                source_rel: "Stalker2/B.dll".into(),
                target_rel: "GameRoot/Stalker2/B.dll".into(),
            },
        ];
        let planned_dirs: Vec<(String, PathBuf, String)> = Vec::new();
        let mut calls = 0;
        let mut rename = |source: &Path, target: &Path| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("injected rename failure"));
            }
            if calls == 3 {
                return Err(std::io::Error::other("injected rollback failure"));
            }
            std::fs::rename(source, target)
        };
        let error =
            apply_migration_plan(&planned, &planned_dirs, &root, &mut rename).unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains("Rolling back Overwrite migration failed"), "{text}");
        assert!(text.contains("injected rollback failure"), "{text}");
        assert!(root.join("GameRoot/Stalker2/A.pak").is_file());
        assert!(source_b.is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

}
