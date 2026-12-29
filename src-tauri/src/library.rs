//! S2MM mod library folders, root `meta.ini` metadata and folder scans.

use crate::model::{ModEntry, NexusRef};
use crate::storage_format;
use crate::tr;
use crate::util;
use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetaFields {
    /// `[General] modid`; zero and missing are both `None`.
    pub mod_id: Option<u64>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub notes: Option<String>,
    pub installation_file: Option<String>,
    /// Separator color as 0xAARRGGBB.
    pub color: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct LibraryScan {
    pub mods: Vec<ModEntry>,
    pub separators: BTreeSet<String>,
    pub warnings: Vec<String>,
}

pub fn mod_content_dir(mods_root: &Path, id: &str) -> PathBuf {
    mods_root.join(id)
}

/// Turns a display name into a safe new mod folder name. Reserved `.s2mm-`
/// prefixes and the `_separator` suffix are handled by the caller helpers.
pub fn safe_mod_folder_name(display: &str) -> String {
    let name = storage_format::sanitize_mod_folder_name(display);
    if name.to_ascii_lowercase().starts_with(".s2mm-") {
        format!("_{}", name.trim_start_matches('.'))
    } else {
        name
    }
}

/// All current directory entry names below the library, used for
/// case-insensitive new-name uniqueness.
pub fn existing_folder_names(mods_root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(mods_root) else {
        return names;
    };
    for entry in entries.flatten() {
        if let Ok(name) = entry.file_name().into_string() {
            names.insert(name);
        }
    }
    names
}

/// Directory-only names for library normalization (stray files are not mods).
pub fn existing_directory_names(mods_root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(mods_root) else {
        return names;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            if let Ok(name) = entry.file_name().into_string() {
                names.insert(name);
            }
        }
    }
    names
}

pub fn meta_is_valid(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return false;
    }
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.chars().any(|ch| ch.is_control() && ch != '\t') {
            return false;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else {
                return false;
            };
            if rest[..end].trim().is_empty() {
                return false;
            }
            continue;
        }
        let Some(eq) = line.find('=') else {
            return false;
        };
        if line[..eq].trim().is_empty() {
            return false;
        }
    }
    true
}

struct ParsedMeta {
    fields: MetaFields,
    present_mod_id: bool,
    present_version: bool,
    present_author: bool,
    present_notes: bool,
    present_installation_file: bool,
}

fn parse_meta_text(text: &str) -> ParsedMeta {
    let get = |key: &str| storage_format::ini_get(text, "General", key);
    let raw_mod_id = get("modid");
    let raw_version = get("version");
    let raw_author = get("author");
    let raw_notes = get("notes");
    let raw_installation = get("installationFile");
    let raw_color = get("color");
    let mod_id = raw_mod_id
        .as_deref()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|id| *id > 0);
    let non_empty = |value: Option<String>| value.filter(|v| !v.is_empty());
    ParsedMeta {
        present_mod_id: raw_mod_id.is_some(),
        present_version: raw_version.is_some(),
        present_author: raw_author.is_some(),
        present_notes: raw_notes.is_some(),
        present_installation_file: raw_installation.is_some(),
        fields: MetaFields {
            mod_id,
            version: non_empty(raw_version),
            author: non_empty(raw_author),
            notes: raw_notes,
            installation_file: non_empty(raw_installation),
            color: raw_color
                .as_deref()
                .and_then(storage_format::parse_meta_color),
        },
    }
}

fn read_meta_parsed(path: &Path) -> Option<ParsedMeta> {
    let text = std::fs::read_to_string(path).ok()?;
    if !meta_is_valid(&text) {
        return None;
    }
    Some(parse_meta_text(&text))
}

pub fn read_meta(path: &Path) -> MetaFields {
    read_meta_parsed(path)
        .map(|parsed| parsed.fields)
        .unwrap_or_default()
}

enum ExistingMeta {
    Missing,
    Valid(String),
    Invalid,
}

fn read_existing_meta(path: &Path) -> ExistingMeta {
    match std::fs::read(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ExistingMeta::Missing,
        Err(_) => ExistingMeta::Invalid,
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) if meta_is_valid(&text) => ExistingMeta::Valid(text),
            _ => ExistingMeta::Invalid,
        },
    }
}

fn backup_meta(path: &Path, backup_dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(backup_dir)?;
    let dest = backup_dir.join(format!(
        "{}-{}-meta.ini",
        util::now(),
        uuid::Uuid::new_v4().simple()
    ));
    if std::fs::rename(path, &dest).is_err() {
        std::fs::copy(path, &dest)?;
        std::fs::remove_file(path)?;
    }
    Ok(dest)
}

fn invalid_meta_warning(path: &Path, backed_up: Option<&Path>) -> String {
    match backed_up {
        Some(dest) => tr!(
            "Invalid meta.ini in {} was backed up to {} and replaced with fresh metadata.",
            "Некорректный meta.ini в {} сохранён в {} и заменён новыми метаданными.",
            path.display(),
            dest.display()
        ),
        None => tr!(
            "Invalid meta.ini in {} was left unchanged because no backup folder is configured.",
            "Некорректный meta.ini в {} оставлен без изменений, потому что папка резервных копий не задана.",
            path.display()
        ),
    }
}

fn apply_mod_meta(text: &str, entry: &ModEntry) -> String {
    let mut text = text.to_string();
    let mod_id = entry
        .nexus
        .as_ref()
        .map(|nexus| nexus.mod_id)
        .filter(|id| *id > 0)
        .map(|id| id.to_string());
    text = storage_format::ini_set(&text, "General", "modid", mod_id.as_deref());
    let version = entry.version.as_deref().filter(|v| !v.is_empty());
    text = storage_format::ini_set(&text, "General", "version", version);
    let author = entry.author.as_deref().filter(|v| !v.is_empty());
    text = storage_format::ini_set(&text, "General", "author", author);
    let archive = entry.archive_name.as_deref().filter(|v| !v.is_empty());
    text = storage_format::ini_set(&text, "General", "installationFile", archive);
    text = storage_format::ini_set(&text, "General", "notes", Some(entry.notes.as_str()));
    text
}

fn sync_meta(path: &Path, entry: &ModEntry, backup_dir: Option<&Path>) -> Result<Option<String>> {
    let existing = read_existing_meta(path);
    let (mut text, warning) = match existing {
        ExistingMeta::Missing => (String::new(), None),
        ExistingMeta::Valid(text) => (text, None),
        ExistingMeta::Invalid => match backup_dir {
            Some(dir) => {
                let backup = backup_meta(path, dir)?;
                (
                    String::new(),
                    Some(invalid_meta_warning(path, Some(&backup))),
                )
            }
            None => bail!("{}", invalid_meta_warning(path, None)),
        },
    };
    let old = match std::fs::read_to_string(path) {
        Ok(value) => Some(value),
        Err(_) => None,
    };
    text = apply_mod_meta(&text, entry);
    if old.as_deref() != Some(text.as_str()) {
        util::write_bytes(path, text.as_bytes())?;
    }
    Ok(warning)
}

#[allow(dead_code)]
pub fn write_meta(path: &Path, entry: &ModEntry) -> Result<()> {
    sync_meta(path, entry, None)?;
    Ok(())
}

pub fn write_meta_with_backup(
    path: &Path,
    entry: &ModEntry,
    backup_dir: Option<&Path>,
) -> Result<Option<String>> {
    sync_meta(path, entry, backup_dir)
}

fn validate_separator_meta(path: &Path, backup_dir: Option<&Path>) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let existing = read_existing_meta(path);
    match existing {
        ExistingMeta::Valid(_) => Ok(None),
        ExistingMeta::Missing => Ok(None),
        ExistingMeta::Invalid => match backup_dir {
            Some(dir) => {
                let backup = backup_meta(path, dir)?;
                util::write_bytes(path, b"[General]\r\n")?;
                Ok(Some(invalid_meta_warning(path, Some(&backup))))
            }
            None => bail!("{}", invalid_meta_warning(path, None)),
        },
    }
}

pub fn write_separator_color(
    path: &Path,
    color: Option<u32>,
    backup_dir: Option<&Path>,
) -> Result<Option<String>> {
    let existing = read_existing_meta(path);
    let (mut text, warning) = match existing {
        ExistingMeta::Missing => {
            if color.is_none() {
                return Ok(None);
            }
            (String::new(), None)
        }
        ExistingMeta::Valid(text) => (text, None),
        ExistingMeta::Invalid => match backup_dir {
            Some(dir) => {
                let backup = backup_meta(path, dir)?;
                (
                    String::new(),
                    Some(invalid_meta_warning(path, Some(&backup))),
                )
            }
            None => bail!("{}", invalid_meta_warning(path, None)),
        },
    };
    let old = std::fs::read_to_string(path).ok();
    text = match color {
        Some(argb) => {
            let raw = storage_format::encode_meta_color(argb);
            storage_format::ini_set_variant_raw(&text, "General", "color", &raw)
        }
        None => storage_format::ini_set(&text, "General", "color", None),
    };
    if old.as_deref() != Some(text.as_str()) {
        util::write_bytes(path, text.as_bytes())?;
    }
    Ok(warning)
}

#[allow(dead_code)]
pub fn scan(mods_root: &Path, existing: &[ModEntry]) -> Result<LibraryScan> {
    scan_impl(mods_root, existing, None, true)
}

pub fn scan_with_backup(
    mods_root: &Path,
    existing: &[ModEntry],
    backup_dir: Option<&Path>,
) -> Result<LibraryScan> {
    scan_impl(mods_root, existing, backup_dir, true)
}

pub fn scan_read_only(mods_root: &Path, existing: &[ModEntry]) -> Result<LibraryScan> {
    scan_impl(mods_root, existing, None, false)
}

fn scan_impl(
    mods_root: &Path,
    existing: &[ModEntry],
    backup_dir: Option<&Path>,
    write: bool,
) -> Result<LibraryScan> {
    let mut result = LibraryScan::default();
    if !mods_root.is_dir() {
        return Ok(result);
    }
    let mut entries: Vec<_> = std::fs::read_dir(mods_root)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by(|a, b| {
        a.file_name()
            .to_string_lossy()
            .to_lowercase()
            .cmp(&b.file_name().to_string_lossy().to_lowercase())
            .then(a.file_name().cmp(&b.file_name()))
    });
    for entry in entries {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = match entry.file_name().into_string() {
            Ok(name) => name,
            Err(_) => {
                result.warnings.push(tr!(
                    "Skipped library entry with a non-UTF-8 name.",
                    "Пропущена запись библиотеки с именем в кодировке не-UTF-8."
                ));
                continue;
            }
        };
        if name.to_ascii_lowercase().starts_with(".s2mm-") {
            result.warnings.push(tr!(
                "Skipped reserved library entry “{}”.",
                "Пропущена служебная запись библиотеки «{}».",
                name
            ));
            continue;
        }
        if !storage_format::is_modlist_name_valid(&name) {
            result.warnings.push(tr!(
                "Skipped library entry “{}” that cannot be stored in modlist.txt.",
                "Пропущена запись библиотеки «{}», которую нельзя записать в modlist.txt.",
                name
            ));
            continue;
        }
        let meta_path = path.join("meta.ini");
        if storage_format::is_separator_folder(&name) {
            if write {
                match validate_separator_meta(&meta_path, backup_dir) {
                    Ok(Some(warning)) => result.warnings.push(warning),
                    Ok(None) => {}
                    Err(error) => result.warnings.push(error.to_string()),
                }
            }
            result.separators.insert(name);
            continue;
        }
        let parsed = read_meta_parsed(&meta_path);
        let existing_entry = existing
            .iter()
            .find(|mod_entry| mod_entry.id == name)
            .cloned();
        let mut entry = match existing_entry {
            Some(mut mod_entry) => {
                mod_entry.id = name.clone();
                mod_entry.name = name.clone();
                if let Some(meta) = &parsed {
                    if meta.present_mod_id {
                        mod_entry.nexus = meta.fields.mod_id.map(|mod_id| {
                            let previous = mod_entry.nexus.as_ref();
                            let file_id = previous
                                .filter(|nexus| nexus.mod_id == mod_id)
                                .and_then(|nexus| nexus.file_id);
                            NexusRef {
                                game_domain: previous
                                    .map(|nexus| nexus.game_domain.clone())
                                    .unwrap_or_else(|| crate::game::NEXUS_DOMAIN.to_string()),
                                mod_id,
                                file_id,
                            }
                        });
                    }
                    if meta.present_version {
                        mod_entry.version = meta.fields.version.clone();
                    }
                    if meta.present_author {
                        mod_entry.author = meta.fields.author.clone();
                    }
                    if meta.present_notes {
                        mod_entry.notes = meta.fields.notes.clone().unwrap_or_default();
                    }
                    if meta.present_installation_file {
                        mod_entry.archive_name = meta.fields.installation_file.clone();
                    }
                }
                mod_entry
            }
            None => {
                let analysis = crate::layout::analyze(&path);
                let fields = parsed
                    .as_ref()
                    .map(|meta| meta.fields.clone())
                    .unwrap_or_default();
                let now = util::now();
                ModEntry {
                    id: name.clone(),
                    name: name.clone(),
                    version: fields.version.or(analysis.version),
                    author: fields.author.or(analysis.author),
                    summary: None,
                    category: None,
                    notes: fields.notes.unwrap_or_default(),
                    installed_at: now,
                    updated_at: now,
                    archive_name: fields.installation_file,
                    nexus: fields.mod_id.map(|mod_id| NexusRef {
                        game_domain: crate::game::NEXUS_DOMAIN.to_string(),
                        mod_id,
                        file_id: None,
                    }),
                    picture_url: None,
                    layout: analysis.layout,
                    root_layout: false,
                    selection: Default::default(),
                    excluded_files: Default::default(),
                    dll_targets: Default::default(),
                    forced_files: Default::default(),
                    forced_dirs: Default::default(),
                    generated_from: None,
                    fixed_targets: Default::default(),
                    needs_setup: false,
                    update: None,
                }
            }
        };
        if write {
            match sync_meta(&meta_path, &entry, backup_dir) {
                Ok(Some(warning)) => result.warnings.push(warning),
                Ok(None) => {}
                Err(error) => result.warnings.push(error.to_string()),
            }
        }
        // Ensure id/name always reflect the folder even if a caller passed an
        // older state entry whose name differed.
        entry.id = name.clone();
        entry.name = name;
        result.mods.push(entry);
    }
    result.mods.sort_by(|a, b| {
        a.id.to_lowercase()
            .cmp(&b.id.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    let present: BTreeSet<String> = result.mods.iter().map(|entry| entry.id.clone()).collect();
    for entry in &mut result.mods {
        if entry
            .generated_from
            .as_ref()
            .is_some_and(|source| !present.contains(source))
        {
            entry.generated_from = None;
        }
    }
    Ok(result)
}

pub fn all_folder_names(scan: &LibraryScan) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = scan
        .mods
        .iter()
        .map(|mod_entry| mod_entry.id.clone())
        .collect();
    names.extend(scan.separators.iter().cloned());
    names
}

/// Reads the `[General] color` value of a separator folder.
pub fn separator_color(mods_root: &Path, id: &str) -> Option<u32> {
    read_meta(&mods_root.join(id).join("meta.ini")).color
}

/// Creates a separator pseudo-mod folder with `meta.ini`, optionally writing
/// the raw QVariant color.
pub fn create_separator_folder(
    mods_root: &Path,
    folder: &str,
    color: Option<u32>,
    backup_dir: Option<&Path>,
) -> Result<Option<String>> {
    if !storage_format::is_separator_folder(folder)
        || !storage_format::is_modlist_name_valid(folder)
    {
        bail!(tr!(
            "Invalid separator folder name",
            "Недопустимое имя папки разделителя"
        ));
    }
    let dir = mods_root.join(folder);
    std::fs::create_dir_all(&dir)?;
    let meta_path = dir.join("meta.ini");
    if !meta_path.exists() {
        util::write_bytes(&meta_path, b"[General]\r\n")?;
    }
    write_separator_color(&meta_path, color, backup_dir)
}

pub fn rename_separator_folder(mods_root: &Path, old: &str, new: &str) -> Result<()> {
    if old == new {
        return Ok(());
    }
    if !storage_format::is_modlist_name_valid(old)
        || !storage_format::is_modlist_name_valid(new)
        || !storage_format::is_separator_folder(old)
        || !storage_format::is_separator_folder(new)
    {
        bail!(tr!(
            "Invalid separator folder name",
            "Недопустимое имя папки разделителя"
        ));
    }
    let old_dir = mods_root.join(old);
    let new_dir = mods_root.join(new);
    if !old_dir.is_dir() {
        bail!(tr!(
            "Separator folder not found: {old}",
            "Папка разделителя не найдена: {old}",
            old = old
        ));
    }
    let collision = existing_folder_names(mods_root).iter().any(|name| {
        !storage_format::names_equal_ignore_case(name, old)
            && storage_format::names_equal_ignore_case(name, new)
    });
    if (new_dir.exists() && !storage_format::names_equal_ignore_case(old, new)) || collision {
        bail!(tr!(
            "A separator folder named “{new}” already exists",
            "Папка разделителя с именем «{new}» уже существует",
            new = new
        ));
    }
    if storage_format::names_equal_ignore_case(old, new) {
        let temp = mods_root.join(format!(
            ".s2mm-separator-rename-{}",
            uuid::Uuid::new_v4().simple()
        ));
        util::move_path(&old_dir, &temp)?;
        if let Err(error) = util::move_path(&temp, &new_dir) {
            let _ = util::move_path(&temp, &old_dir);
            return Err(error.into());
        }
    } else {
        util::move_path(&old_dir, &new_dir)?;
    }
    Ok(())
}

pub fn remove_separator_folder(mods_root: &Path, id: &str) -> Result<()> {
    if !storage_format::is_modlist_name_valid(id) || !storage_format::is_separator_folder(id) {
        bail!(tr!(
            "Invalid separator folder name",
            "Недопустимое имя папки разделителя"
        ));
    }
    let dir = mods_root.join(id);
    if !dir.is_dir() {
        bail!(tr!(
            "Separator folder not found: {id}",
            "Папка разделителя не найдена: {id}",
            id = id
        ));
    }
    std::fs::remove_dir_all(&dir).with_context(|| {
        tr!(
            "Removing separator folder {id}",
            "Удаление папки разделителя {id}",
            id = id
        )
    })?;
    Ok(())
}

pub fn rename_mod_folder(mods_root: &Path, old: &str, new: &str) -> Result<()> {
    if old == new {
        return Ok(());
    }
    if !storage_format::is_modlist_name_valid(old) || !storage_format::is_modlist_name_valid(new) {
        bail!(tr!(
            "Invalid mod folder name",
            "Недопустимое имя папки мода"
        ));
    }
    let old_dir = mods_root.join(old);
    let new_dir = mods_root.join(new);
    if !old_dir.is_dir() {
        bail!(tr!(
            "Mod folder not found: {old}",
            "Папка мода не найдена: {old}",
            old = old
        ));
    }
    if new_dir.exists() && !storage_format::names_equal_ignore_case(old, new) {
        bail!(tr!(
            "A mod folder named “{new}” already exists",
            "Папка мода с именем «{new}» уже существует",
            new = new
        ));
    }
    if storage_format::names_equal_ignore_case(old, new) {
        let temp = mods_root.join(format!(".s2mm-rename-{}", uuid::Uuid::new_v4().simple()));
        util::move_path(&old_dir, &temp)?;
        if let Err(error) = util::move_path(&temp, &new_dir) {
            let _ = util::move_path(&temp, &old_dir);
            return Err(error.into());
        }
    } else {
        util::move_path(&old_dir, &new_dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NexusRef;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "s2mm-library-{label}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(name: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": name,
            "name": name,
            "version": "1.0",
            "author": "Author",
            "summary": "Keep summary",
            "installedAt": 1,
            "updatedAt": 2,
            "archiveName": "archive.zip",
            "nexus": { "gameDomain": "stalker2heartofchornobyl", "modId": 42, "fileId": 7 },
            "pictureUrl": "pic",
            "notes": "State notes",
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap()
    }

    #[test]
    fn scan_adopts_mod_folders_from_meta_and_content_root() {
        let root = temp("adopt");
        let mods = root.join("mods");
        let dir = mods.join("Loot Mod");
        std::fs::create_dir_all(dir.join("Stalker2/Content/Paks")).unwrap();
        std::fs::write(dir.join("Loot_P.pak"), b"pak").unwrap();
        std::fs::write(
            dir.join("meta.ini"),
            "[General]\r\nmodid=123\r\nversion=2.1\r\nauthor=Jane\r\nnotes=Read me\r\ninstallationFile=Loot.zip\r\ncategory=\"-1,\"\r\ncomments=keep me\r\n",
        )
        .unwrap();
        let scan = scan(&mods, &[]).unwrap();
        assert_eq!(scan.mods.len(), 1);
        let m = &scan.mods[0];
        assert_eq!(m.id, "Loot Mod");
        assert_eq!(m.name, "Loot Mod");
        assert_eq!(m.version.as_deref(), Some("2.1"));
        assert_eq!(m.author.as_deref(), Some("Jane"));
        assert_eq!(m.notes, "Read me");
        assert_eq!(m.archive_name.as_deref(), Some("Loot.zip"));
        assert_eq!(
            m.nexus,
            Some(NexusRef {
                game_domain: "stalker2heartofchornobyl".into(),
                mod_id: 123,
                file_id: None
            })
        );
        assert!(!m.root_layout);
        assert!(
            !m.needs_setup,
            "adopted pre-extracted folders never require FOMOD setup"
        );
        assert_eq!(m.layout.root, "");
        assert!(!m.layout.base.is_empty());
        let meta = std::fs::read_to_string(dir.join("meta.ini")).unwrap();
        assert!(meta.contains("comments=keep me"), "{meta}");
        assert!(meta.contains("category=\"-1,\""), "{meta}");
        assert!(meta.contains("modid=123"), "{meta}");
        assert!(
            !dir.join("files").exists(),
            "mod content root must not gain a files/ wrapper"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_clears_dangling_generated_from_links() {
        let root = temp("generated-link");
        let mods = root.join("mods");
        let patch_dir = mods.join("Patch");
        std::fs::create_dir_all(&patch_dir).unwrap();
        std::fs::write(patch_dir.join("Patch_P.pak"), b"patch").unwrap();
        let mut patch = entry("Patch");
        patch.generated_from = Some("Missing Base".into());
        let first = scan(&mods, &[entry("Missing Base"), patch.clone()]).unwrap();
        assert_eq!(first.mods.len(), 1);
        assert_eq!(first.mods[0].id, "Patch");
        assert_eq!(first.mods[0].generated_from, None);
        // A link to a mod that is still present is kept.
        std::fs::create_dir_all(mods.join("Missing Base")).unwrap();
        std::fs::write(mods.join("Missing Base/Base_P.pak"), b"base").unwrap();
        let valid = scan(&mods, &[entry("Missing Base"), patch]).unwrap();
        let patch_entry = valid.mods.iter().find(|m| m.id == "Patch").unwrap();
        assert_eq!(patch_entry.generated_from.as_deref(), Some("Missing Base"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_drops_missing_state_entries_and_meta_is_authoritative_for_overlap() {
        let root = temp("existing");
        let mods = root.join("mods");
        let dir = mods.join("Loot Mod");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("meta.ini"),
            "[General]\r\nmodid=77\r\nversion=3.0\r\nauthor=\r\nnotes=From meta\r\ninstallationFile=\r\n",
        )
        .unwrap();
        let mut existing = entry("Loot Mod");
        existing.summary = Some("S2MM only".into());
        existing.nexus = Some(NexusRef {
            game_domain: "stalker2heartofchornobyl".into(),
            mod_id: 42,
            file_id: Some(7),
        });
        let mut gone = entry("Gone");
        gone.id = "Gone".into();
        gone.name = "Gone".into();
        let scan = scan(&mods, &[existing, gone]).unwrap();
        assert_eq!(scan.mods.len(), 1);
        let m = &scan.mods[0];
        assert_eq!(m.version.as_deref(), Some("3.0"));
        assert_eq!(m.author, None);
        assert_eq!(m.notes, "From meta");
        assert_eq!(m.archive_name, None);
        assert_eq!(m.summary.as_deref(), Some("S2MM only"));
        assert_eq!(m.nexus.as_ref().map(|n| n.mod_id), Some(77));
        assert_eq!(m.nexus.as_ref().and_then(|n| n.file_id), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_skips_reserved_and_unrepresentable_folders_with_warnings() {
        let root = temp("skip");
        let mods = root.join("mods");
        for name in [".s2mm-tmp-1", " leading", "a\nb", "Good"] {
            std::fs::create_dir_all(mods.join(name)).unwrap();
            std::fs::write(mods.join(name).join("x.txt"), b"x").unwrap();
        }
        std::fs::create_dir_all(mods.join("Group_separator")).unwrap();
        let scan = scan(&mods, &[]).unwrap();
        assert_eq!(
            scan.mods.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["Good"]
        );
        assert_eq!(
            scan.separators,
            BTreeSet::from(["Group_separator".to_string()])
        );
        assert_eq!(scan.warnings.len(), 3, "{:?}", scan.warnings);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_backs_up_invalid_meta_and_writes_fresh_metadata() {
        let root = temp("invalid");
        let mods = root.join("mods");
        let backups = root.join("meta-ini-backups");
        let dir = mods.join("Broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Broken_P.pak"), b"pak").unwrap();
        std::fs::write(dir.join("meta.ini"), b"\x00\xffnot ini").unwrap();
        let mut existing = entry("Broken");
        existing.version = Some("9.9".into());
        existing.notes = "Fresh notes".into();
        let scan = scan_with_backup(&mods, &[existing], Some(&backups)).unwrap();
        assert_eq!(scan.mods.len(), 1);
        assert!(
            scan.warnings.iter().any(|w| w.contains("meta.ini")),
            "{:?}",
            scan.warnings
        );
        let backups: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(backups.len(), 1);
        assert!(backups[0]
            .file_name()
            .to_string_lossy()
            .ends_with("-meta.ini"));
        let meta = std::fs::read_to_string(dir.join("meta.ini")).unwrap();
        assert!(meta.contains("version=9.9"), "{meta}");
        assert!(meta.contains("notes=Fresh notes"), "{meta}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_meta_updates_only_overlap_and_preserves_unknown_lines_and_eol() {
        let root = temp("write");
        let dir = root.join("m");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("meta.ini");
        let original = "; top\n[General]\ngameName=stalker2\nmodid=0\nversion=old\nauthor=Old\nnotes=\nnewestVersion=1\ninstallationFile=old.zip\ncategory=\"-1,\"\ncolor=@Variant(keep)\n\n[installedFiles]\n1\\fileid=5\n";
        std::fs::write(&path, original).unwrap();
        let mut e = entry("m");
        e.version = Some("2.0".into());
        e.author = None;
        e.notes = "New notes".into();
        e.archive_name = Some("new.zip".into());
        e.nexus = Some(NexusRef {
            game_domain: "stalker2heartofchornobyl".into(),
            mod_id: 99,
            file_id: Some(3),
        });
        write_meta(&path, &e).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("modid=99"), "{text}");
        assert!(text.contains("version=2.0"), "{text}");
        assert!(
            !text.contains("author="),
            "cleared author key must be removed: {text}"
        );
        assert!(text.contains("notes=New notes"), "{text}");
        assert!(text.contains("installationFile=new.zip"), "{text}");
        for keep in [
            "; top\n",
            "gameName=stalker2",
            "newestVersion=1",
            "category=\"-1,\"",
            "color=@Variant(keep)",
            "1\\fileid=5",
        ] {
            assert!(
                text.contains(keep),
                "missing preserved {keep:?} in:\n{text}"
            );
        }
        assert!(
            !text.contains("\r\n"),
            "existing LF line endings must be kept: {text:?}"
        );
        // Writing the same entry again does not change the file.
        let again = std::fs::read(&path).unwrap();
        write_meta(&path, &e).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), again);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_meta_refuses_invalid_without_backup_and_read_meta_roundtrips() {
        let root = temp("read");
        let path = root.join("meta.ini");
        std::fs::write(&path, b"\0bad").unwrap();
        assert!(write_meta(&path, &entry("m")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"\0bad");
        std::fs::write(
            &path,
            "[General]\r\nmodid=12\r\nversion=1.5\r\nauthor=Ann\r\nnotes=Note\r\ninstallationFile=A.zip\r\ncolor=@Variant(ignored)\r\n",
        )
        .unwrap();
        let fields = read_meta(&path);
        assert_eq!(fields.mod_id, Some(12));
        assert_eq!(fields.version.as_deref(), Some("1.5"));
        assert_eq!(fields.author.as_deref(), Some("Ann"));
        assert_eq!(fields.notes.as_deref(), Some("Note"));
        assert_eq!(fields.installation_file.as_deref(), Some("A.zip"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separator_color_uses_raw_variant_and_reset_removes_key() {
        let root = temp("color");
        let dir = root.join("Group_separator");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("meta.ini");
        std::fs::write(&path, "[General]\r\nkeep=1\r\n").unwrap();
        crate::library::write_separator_color(&path, Some(0xFF112233), None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("keep=1"), "{text}");
        let color_line = text.lines().find(|l| l.starts_with("color=")).unwrap();
        assert!(
            color_line.starts_with("color=@Variant("),
            "raw variant must not be double-encoded: {color_line}"
        );
        assert!(!color_line.starts_with("color=@@"), "{color_line}");
        assert_eq!(read_meta(&path).color, Some(0xFF112233));
        crate::library::write_separator_color(&path, None, None).unwrap();
        let reset = std::fs::read_to_string(&path).unwrap();
        assert!(!reset.contains("color="), "{reset}");
        assert!(reset.contains("keep=1"), "{reset}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_mod_folder_handles_case_only_rename() {
        let root = temp("rename");
        let mods = root.join("mods");
        std::fs::create_dir_all(mods.join("My Mod")).unwrap();
        std::fs::write(mods.join("My Mod/file.pak"), b"x").unwrap();
        rename_mod_folder(&mods, "My Mod", "my mod").unwrap();
        assert!(mods.join("my mod/file.pak").is_file());
        assert!(!mods.join("My Mod").exists());
        assert_eq!(std::fs::read(mods.join("my mod/file.pak")).unwrap(), b"x");
        rename_mod_folder(&mods, "my mod", "Renamed").unwrap();
        assert!(mods.join("Renamed/file.pak").is_file());
        rename_mod_folder(&mods, "Renamed", "Переименован").unwrap();
        rename_mod_folder(&mods, "Переименован", "переименован").unwrap();
        assert!(mods.join("переименован/file.pak").is_file());
        assert!(!mods.join("Переименован").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn all_folder_names_contains_mods_and_separators() {
        let scan = LibraryScan {
            mods: vec![entry("A")],
            separators: BTreeSet::from(["S_separator".to_string()]),
            warnings: Vec::new(),
        };
        assert_eq!(
            all_folder_names(&scan),
            BTreeSet::from(["A".to_string(), "S_separator".to_string()])
        );
    }
    #[test]
    fn scan_unwraps_single_folder_with_root_meta_ini_present() {
        let root = temp("wrapper-meta");
        let mods = root.join("mods");
        let dir = mods.join("Wrapped");
        std::fs::create_dir_all(dir.join("Inner")).unwrap();
        std::fs::write(dir.join("meta.ini"), "[General]\r\nversion=1\r\n").unwrap();
        std::fs::write(dir.join("Inner/Mod_P.pak"), b"pak").unwrap();
        let scan = scan(&mods, &[]).unwrap();
        assert_eq!(scan.mods.len(), 1);
        let entry = &scan.mods[0];
        assert_eq!(
            entry.layout.root, "Inner",
            "root meta.ini must not block wrapper detection"
        );
        assert!(!entry.layout.fomod);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn scan_backs_up_invalid_separator_meta_ini() {
        let root = temp("sep-meta");
        let mods = root.join("mods");
        let backups = root.join("backups");
        let sep = mods.join("Group_separator");
        std::fs::create_dir_all(&sep).unwrap();
        std::fs::write(sep.join("meta.ini"), b"\0bad").unwrap();
        let scan = scan_with_backup(&mods, &[], Some(&backups)).unwrap();
        assert!(scan.separators.contains("Group_separator"));
        assert!(
            scan.warnings.iter().any(|w| w.contains("meta.ini")),
            "{:?}",
            scan.warnings
        );
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
        let meta = std::fs::read_to_string(sep.join("meta.ini")).unwrap();
        assert!(meta.contains("[General]"), "{meta}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_skips_non_utf8_folder_names() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let root = temp("non-utf8");
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let bad = mods.join(OsString::from_vec(vec![b'b', b'a', b'd', 0xff]));
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("x.txt"), b"x").unwrap();
        std::fs::create_dir_all(mods.join("Good")).unwrap();
        std::fs::write(mods.join("Good/x.txt"), b"x").unwrap();
        let scan = scan(&mods, &[]).unwrap();
        assert_eq!(
            scan.mods.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["Good"]
        );
        assert!(
            scan.warnings.iter().any(|w| w.contains("non-UTF-8")),
            "{:?}",
            scan.warnings
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_separator_folder_creates_meta_and_raw_color_codec() {
        let root = temp("sep-create");
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        create_separator_folder(&mods, "Group_separator", Some(0xFF112233), None).unwrap();
        let meta_path = mods.join("Group_separator/meta.ini");
        assert!(meta_path.is_file());
        let text = std::fs::read_to_string(&meta_path).unwrap();
        assert!(text.contains("[General]"), "{text}");
        let color_line = text.lines().find(|l| l.starts_with("color=")).unwrap();
        assert!(color_line.starts_with("color=@Variant("), "{color_line}");
        assert!(!color_line.starts_with("color=@@"), "{color_line}");
        assert_eq!(separator_color(&mods, "Group_separator"), Some(0xFF112233));

        create_separator_folder(&mods, "Plain_separator", None, None).unwrap();
        let plain = mods.join("Plain_separator/meta.ini");
        assert!(plain.is_file());
        assert_eq!(std::fs::read_to_string(&plain).unwrap(), "[General]\r\n");
        assert_eq!(separator_color(&mods, "Plain_separator"), None);
        assert!(create_separator_folder(&mods, "NotASeparator", None, None).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_and_remove_separator_folder_handle_case_only_and_collisions() {
        let root = temp("sep-rename");
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        create_separator_folder(&mods, "Group_separator", Some(0xFF123456), None).unwrap();
        std::fs::write(mods.join("Group_separator/extra.txt"), b"keep").unwrap();
        create_separator_folder(&mods, "Other_separator", None, None).unwrap();

        assert!(rename_separator_folder(&mods, "Group_separator", "other_separator").is_err());
        rename_separator_folder(&mods, "Group_separator", "group_separator").unwrap();
        assert!(mods.join("group_separator/extra.txt").is_file());
        assert!(!mods.join("Group_separator").exists());
        assert_eq!(separator_color(&mods, "group_separator"), Some(0xFF123456));
        rename_separator_folder(&mods, "group_separator", "Renamed Group_separator").unwrap();
        assert!(mods.join("Renamed Group_separator/meta.ini").is_file());
        assert!(!mods.join("group_separator").exists());
        assert!(rename_separator_folder(&mods, "Missing_separator", "Another_separator").is_err());

        remove_separator_folder(&mods, "Renamed Group_separator").unwrap();
        assert!(!mods.join("Renamed Group_separator").exists());
        assert!(remove_separator_folder(&mods, "Renamed Group_separator").is_err());
        assert!(remove_separator_folder(&mods, "Mod Folder").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_separator_folder_rejects_unicode_case_collision() {
        let root = temp("sep-cyrillic");
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        create_separator_folder(&mods, "Группа_separator", None, None).unwrap();
        create_separator_folder(&mods, "Другое_separator", None, None).unwrap();

        assert!(rename_separator_folder(&mods, "Другое_separator", "группа_separator").is_err());
        assert!(mods.join("Другое_separator").is_dir());
        rename_separator_folder(&mods, "Группа_separator", "группа_separator").unwrap();
        assert!(mods.join("группа_separator").is_dir());
        assert!(!mods.join("Группа_separator").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
