//! S2MM profile folders: `profiles/<Name>/modlist.txt` and `settings.ini`,
//! normalized against the current library folder names.

use crate::storage_format;
use crate::tr;
use crate::util;
use anyhow::{bail, Context, Result};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileEntry {
    Mod { id: String, enabled: bool },
    Separator { id: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileData {
    pub entries: Vec<ProfileEntry>,
    pub collapsed: BTreeSet<String>,
}

pub fn profiles_root(data: &Path) -> PathBuf {
    data.join("profiles")
}

#[derive(Clone, Debug)]
struct ProfileFileSnapshot {
    path: PathBuf,
    content: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default)]
pub struct ProfilesSnapshot {
    root_existed: bool,
    dirs: BTreeSet<String>,
    files: Vec<ProfileFileSnapshot>,
}

/// Captures the profile modlist and settings files before a multi-file operation
/// so a failed operation can restore the previous on-disk state.
pub fn snapshot_profiles(root: &Path) -> Result<ProfilesSnapshot> {
    let mut snapshot = ProfilesSnapshot {
        root_existed: root.is_dir(),
        ..ProfilesSnapshot::default()
    };
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(snapshot),
        Err(error) => {
            return Err(error).with_context(|| tr!("Reading {}", "Чтение {}", root.display()))
        }
    };
    for entry in entries {
        let entry = entry?;
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        snapshot.dirs.insert(name);
        for file_name in ["modlist.txt", "settings.ini"] {
            let path = entry.path().join(file_name);
            let content = match std::fs::read(&path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(error)
                        .with_context(|| tr!("Reading {}", "Чтение {}", path.display()))
                }
            };
            snapshot.files.push(ProfileFileSnapshot { path, content });
        }
    }
    Ok(snapshot)
}

fn record_first_error(first_error: &mut Option<anyhow::Error>, error: anyhow::Error) {
    if first_error.is_none() {
        *first_error = Some(error);
    }
}

fn cleanup_new_profile_dirs(
    entries: impl Iterator<Item = std::io::Result<(String, PathBuf)>>,
    snapshot: &ProfilesSnapshot,
    first_error: &mut Option<anyhow::Error>,
) {
    for entry in entries {
        let (name, path) = match entry {
            Ok(entry) => entry,
            Err(error) => {
                record_first_error(first_error, error.into());
                continue;
            }
        };
        if !path.is_dir() {
            continue;
        }
        if snapshot.dirs.contains(&name) {
            continue;
        }
        for file_name in ["modlist.txt", "settings.ini"] {
            match std::fs::remove_file(path.join(file_name)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => record_first_error(first_error, error.into()),
            }
        }
        match std::fs::remove_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => record_first_error(first_error, error.into()),
        }
    }
}

/// Restores files captured by [`snapshot_profiles`], skipping unchanged files
/// and removing profile directories created by the failed operation.
pub fn restore_profiles(root: &Path, snapshot: &ProfilesSnapshot) -> Result<()> {
    let mut first_error: Option<anyhow::Error> = None;
    for file in &snapshot.files {
        let unchanged = match std::fs::read(&file.path) {
            Ok(current) => file.content.as_deref() == Some(current.as_slice()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => file.content.is_none(),
            Err(_) => false,
        };
        if unchanged {
            continue;
        }
        match &file.content {
            Some(bytes) => {
                if let Err(error) = util::write_bytes(&file.path, bytes) {
                    record_first_error(&mut first_error, error);
                }
            }
            None => match std::fs::remove_file(&file.path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => record_first_error(&mut first_error, error.into()),
            },
        }
    }
    match std::fs::read_dir(root) {
        Ok(entries) => {
            let entries = entries.map(|entry| {
                entry.map(|entry| {
                    (
                        entry.file_name().to_string_lossy().into_owned(),
                        entry.path(),
                    )
                })
            });
            cleanup_new_profile_dirs(entries, snapshot, &mut first_error);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => record_first_error(&mut first_error, error.into()),
    }
    if !snapshot.root_existed {
        match std::fs::remove_dir(root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => record_first_error(&mut first_error, error.into()),
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn safe_existing_name(name: &str) -> bool {
    storage_format::is_modlist_name_valid(name) && !name.to_ascii_lowercase().starts_with(".s2mm-")
}

pub fn ensure_default_profile(root: &Path) -> Result<()> {
    if !scan_profiles(root).is_empty() {
        return Ok(());
    }
    let dir = root.join("Default");
    std::fs::create_dir_all(&dir)?;
    if !dir.join("modlist.txt").is_file() {
        write_modlist_file(&dir, &[])?;
    }
    if !dir.join("settings.ini").is_file() {
        util::write_bytes(&dir.join("settings.ini"), b"")?;
    }
    Ok(())
}

pub fn scan_profiles(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir() && entry.path().join("modlist.txt").is_file())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| safe_existing_name(name))
        .collect();
    names.sort_by(|a, b| {
        storage_format::name_key(a)
            .cmp(&storage_format::name_key(b))
            .then(a.cmp(b))
    });
    names
}

pub fn validate_new_name(name: &str) -> Result<()> {
    if !storage_format::is_modlist_name_valid(name) {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    let invalid_windows = name.chars().any(|ch| {
        matches!(ch, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') || ch.is_control()
    });
    if invalid_windows || name.ends_with('.') || name.ends_with(' ') {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    if storage_format::is_separator_folder(name) {
        bail!(tr!(
            "Profile name must not end in _separator: {name}",
            "Имя профиля не должно заканчиваться на _separator: {name}",
            name = name
        ));
    }
    if name.to_ascii_lowercase().starts_with(".s2mm-") {
        bail!(tr!(
            "Profile name uses a reserved prefix: {name}",
            "Имя профиля использует зарезервированный префикс: {name}",
            name = name
        ));
    }
    Ok(())
}

fn read_entries(dir: &Path) -> Vec<ProfileEntry> {
    let text = std::fs::read_to_string(dir.join("modlist.txt")).unwrap_or_default();
    storage_format::parse_modlist(&text)
        .into_iter()
        .rev()
        .map(|entry| {
            if storage_format::is_separator_folder(&entry.name) {
                ProfileEntry::Separator { id: entry.name }
            } else {
                ProfileEntry::Mod {
                    id: entry.name,
                    enabled: entry.enabled,
                }
            }
        })
        .collect()
}

fn write_modlist_file(dir: &Path, entries: &[ProfileEntry]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let file_entries: Vec<storage_format::ModlistEntry> = entries
        .iter()
        .rev()
        .map(|entry| match entry {
            ProfileEntry::Mod { id, enabled } => storage_format::ModlistEntry {
                name: id.clone(),
                enabled: *enabled,
            },
            ProfileEntry::Separator { id } => storage_format::ModlistEntry {
                name: id.clone(),
                enabled: true,
            },
        })
        .collect();
    let text = storage_format::write_modlist(&file_entries);
    util::write_bytes(&dir.join("modlist.txt"), text.as_bytes())
}

fn load_profile_impl(
    root: &Path,
    name: &str,
    known: &BTreeSet<String>,
    write: bool,
) -> Result<ProfileData> {
    if !safe_existing_name(name) {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    let dir = root.join(name);
    if !dir.join("modlist.txt").is_file() {
        bail!(tr!(
            "Profile not found: {name}",
            "Профиль не найден: {name}",
            name = name
        ));
    }
    let entries = read_entries(&dir);
    let (entries, changed) = normalize_entries(entries, known);
    if changed && write {
        write_modlist_file(&dir, &entries)?;
    }
    let settings = std::fs::read_to_string(dir.join("settings.ini")).unwrap_or_default();
    let collapsed =
        storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators")
            .into_iter()
            .collect();
    Ok(ProfileData { entries, collapsed })
}
pub fn load_profile(root: &Path, name: &str, known: &BTreeSet<String>) -> Result<ProfileData> {
    load_profile_impl(root, name, known, true)
}
pub fn load_profile_read_only(
    root: &Path,
    name: &str,
    known: &BTreeSet<String>,
) -> Result<ProfileData> {
    load_profile_impl(root, name, known, false)
}

fn write_collapsed_settings(dir: &Path, collapsed: &BTreeSet<String>) -> Result<()> {
    let path = dir.join("settings.ini");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let items: Vec<String> = collapsed.iter().cloned().collect();
    let updated =
        storage_format::ini_set_list(&existing, "UserInterface", "collapsed_separators", &items);
    if updated != existing || !path.exists() {
        util::write_bytes(&path, updated.as_bytes())?;
    }
    Ok(())
}

pub fn save_profile(root: &Path, name: &str, data: &ProfileData) -> Result<()> {
    if !safe_existing_name(name) {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    let dir = root.join(name);
    std::fs::create_dir_all(&dir)?;
    write_modlist_file(&dir, &data.entries)?;
    write_collapsed_settings(&dir, &data.collapsed)?;
    Ok(())
}

/// Writes only `[UserInterface] collapsed_separators` to the profile's
/// settings.ini, leaving modlist.txt untouched.
pub fn save_collapsed(root: &Path, name: &str, collapsed: &BTreeSet<String>) -> Result<()> {
    if !safe_existing_name(name) {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    let dir = root.join(name);
    if !dir.join("modlist.txt").is_file() {
        bail!(tr!(
            "Profile not found: {name}",
            "Профиль не найден: {name}",
            name = name
        ));
    }
    write_collapsed_settings(&dir, collapsed)
}

/// Applies a collapsed-separator list update to every profile, rewriting only
/// profiles whose settings.ini changed.
pub fn update_all_collapsed(
    root: &Path,
    mut f: impl FnMut(&mut BTreeSet<String>) -> bool,
) -> Result<()> {
    for name in scan_profiles(root) {
        let dir = root.join(&name);
        let text = std::fs::read_to_string(dir.join("settings.ini")).unwrap_or_default();
        let mut collapsed: BTreeSet<String> =
            storage_format::ini_get_list(&text, "UserInterface", "collapsed_separators")
                .into_iter()
                .collect();
        if f(&mut collapsed) {
            write_collapsed_settings(&dir, &collapsed)?;
        }
    }
    Ok(())
}

pub fn normalize_entries(
    entries: Vec<ProfileEntry>,
    known: &BTreeSet<String>,
) -> (Vec<ProfileEntry>, bool) {
    let mut by_lower: HashMap<String, Vec<String>> = HashMap::new();
    for id in known {
        by_lower
            .entry(storage_format::name_key(id))
            .or_default()
            .push(id.clone());
    }
    let canonical = |id: &str| -> Option<String> {
        if known.contains(id) {
            return Some(id.to_string());
        }
        let matches = by_lower.get(&storage_format::name_key(id))?;
        (matches.len() == 1).then(|| matches[0].clone())
    };
    let mut next = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in &entries {
        let (id, was_separator, enabled) = match entry {
            ProfileEntry::Mod { id, enabled } => (id, false, *enabled),
            ProfileEntry::Separator { id } => (id, true, true),
        };
        let Some(id) = canonical(id) else { continue };
        if !seen.insert(id.clone()) {
            continue;
        }
        if storage_format::is_separator_folder(&id) {
            next.push(ProfileEntry::Separator { id });
        } else if !was_separator {
            next.push(ProfileEntry::Mod { id, enabled });
        }
    }
    let mut remaining: Vec<&String> = known.iter().collect();
    remaining.sort_by(|a, b| {
        storage_format::name_key(a)
            .cmp(&storage_format::name_key(b))
            .then(a.cmp(b))
    });
    for id in remaining {
        if seen.contains(id) {
            continue;
        }
        if storage_format::is_separator_folder(id) {
            next.push(ProfileEntry::Separator { id: id.clone() });
        } else {
            next.push(ProfileEntry::Mod {
                id: id.clone(),
                enabled: false,
            });
        }
    }
    let changed =
        next.len() != entries.len() || next.iter().zip(entries.iter()).any(|(new, old)| new != old);
    (next, changed)
}

fn ensure_profile_absent(root: &Path, name: &str, allow: Option<&str>) -> Result<()> {
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let existing = entry.file_name().to_string_lossy().into_owned();
            let allowed =
                allow.is_some_and(|old| storage_format::names_equal_ignore_case(old, &existing));
            if storage_format::names_equal_ignore_case(&existing, name) && !allowed {
                bail!(tr!(
                    "A profile named “{existing}” already exists",
                    "Профиль с именем «{existing}» уже существует",
                    existing = existing
                ));
            }
        }
    }
    let allowed = allow.is_some_and(|old| storage_format::names_equal_ignore_case(old, name));
    if root.join(name).exists() && !allowed {
        bail!(tr!(
            "A profile named “{name}” already exists",
            "Профиль с именем «{name}» уже существует",
            name = name
        ));
    }
    Ok(())
}

pub fn create_profile(
    root: &Path,
    name: &str,
    entries: Vec<ProfileEntry>,
    copy_from: Option<&str>,
) -> Result<()> {
    validate_new_name(name)?;
    std::fs::create_dir_all(root)?;
    ensure_profile_absent(root, name, None)?;
    let dir = root.join(name);
    if let Some(source) = copy_from {
        if !safe_existing_name(source) {
            bail!(tr!(
                "Invalid profile name: {source}",
                "Недопустимое имя профиля: {source}",
                source = source
            ));
        }
        let src = root.join(source);
        if !src.is_dir() {
            bail!(tr!(
                "Profile not found: {source}",
                "Профиль не найден: {source}",
                source = source
            ));
        }
        util::copy_dir(&src, &dir)?;
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    write_modlist_file(&dir, &entries)?;
    util::write_bytes(&dir.join("settings.ini"), b"")?;
    Ok(())
}

pub fn rename_profile(root: &Path, old: &str, new: &str) -> Result<()> {
    if !safe_existing_name(old) {
        bail!(tr!(
            "Invalid profile name: {old}",
            "Недопустимое имя профиля: {old}",
            old = old
        ));
    }
    validate_new_name(new)?;
    if old == new {
        return Ok(());
    }
    let old_dir = root.join(old);
    if !old_dir.is_dir() {
        bail!(tr!(
            "Profile not found: {old}",
            "Профиль не найден: {old}",
            old = old
        ));
    }
    ensure_profile_absent(root, new, Some(old))?;
    let new_dir = root.join(new);
    if storage_format::names_equal_ignore_case(old, new) {
        let temp = root.join(format!(
            ".s2mm-profile-rename-{}",
            uuid::Uuid::new_v4().simple()
        ));
        util::move_path(&old_dir, &temp).with_context(|| {
            tr!(
                "Renaming profile {old}",
                "Переименование профиля {old}",
                old = old
            )
        })?;
        if let Err(error) = util::move_path(&temp, &new_dir) {
            let _ = util::move_path(&temp, &old_dir);
            return Err(error).with_context(|| {
                tr!(
                    "Renaming profile {old} to {new}",
                    "Переименование профиля {old} в {new}",
                    old = old,
                    new = new
                )
            });
        }
    } else {
        util::move_path(&old_dir, &new_dir).with_context(|| {
            tr!(
                "Renaming profile {old} to {new}",
                "Переименование профиля {old} в {new}",
                old = old,
                new = new
            )
        })?;
    }
    Ok(())
}

pub fn remove_profile(root: &Path, name: &str) -> Result<()> {
    if !safe_existing_name(name) {
        bail!(tr!(
            "Invalid profile name: {name}",
            "Недопустимое имя профиля: {name}",
            name = name
        ));
    }
    let dir = root.join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

pub fn update_all_modlists(
    root: &Path,
    mut f: impl FnMut(&mut Vec<ProfileEntry>) -> bool,
) -> Result<()> {
    for name in scan_profiles(root) {
        let dir = root.join(&name);
        let mut entries = read_entries(&dir);
        if f(&mut entries) {
            write_modlist_file(&dir, &entries)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_format;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "s2mm-profiles-{label}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn known(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn ensure_default_profile_creates_header_only_modlist() {
        let root = temp("default");
        ensure_default_profile(&root).unwrap();
        assert_eq!(scan_profiles(&root), vec!["Default".to_string()]);
        let text = std::fs::read_to_string(root.join("Default/modlist.txt")).unwrap();
        assert_eq!(text, format!("{}\r\n", storage_format::MODLIST_HEADER));
        assert_eq!(
            std::fs::read_to_string(root.join("Default/settings.ini")).unwrap(),
            ""
        );
        // A second call is a no-op and does not recreate a deleted custom profile.
        std::fs::create_dir_all(root.join("Custom")).unwrap();
        std::fs::write(
            root.join("Custom/modlist.txt"),
            format!("{}\r\n", storage_format::MODLIST_HEADER),
        )
        .unwrap();
        std::fs::remove_dir_all(root.join("Default")).unwrap();
        ensure_default_profile(&root).unwrap();
        assert_eq!(scan_profiles(&root), vec!["Custom".to_string()]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_profiles_finds_modlist_dirs_case_insensitively_sorted() {
        let root = temp("scan");
        for (name, modlist) in [
            ("beta", true),
            ("Alpha", true),
            ("gamma", false),
            (".s2mm-x", true),
        ] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            if modlist {
                std::fs::write(
                    root.join(name).join("modlist.txt"),
                    storage_format::MODLIST_HEADER,
                )
                .unwrap();
            }
        }
        assert_eq!(
            scan_profiles(&root),
            vec!["Alpha".to_string(), "beta".to_string()]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn validate_new_name_enforces_folder_rules_and_reserved_names() {
        for valid in ["Default", "My profile", "Моды", "A (2)"] {
            validate_new_name(valid).unwrap_or_else(|e| panic!("{valid:?} must be valid: {e:#}"));
        }
        for invalid in [
            "",
            " ",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a\nb",
            "a\rb",
            "a\0b",
            " leading",
            "trailing ",
            "trailing.",
            "bad:name",
            "bad*name",
            "bad?name",
            "bad\"name",
            "bad|name",
            "bad<name",
            "bad>name",
            "Group_separator",
            ".s2mm-tmp",
        ] {
            assert!(
                validate_new_name(invalid).is_err(),
                "{invalid:?} must be rejected"
            );
        }
        std::fs::remove_dir_all(temp("validate-unused")).unwrap();
    }

    #[test]
    fn load_profile_parses_modlist_order_separators_and_settings() {
        let root = temp("load");
        let dir = root.join("Pack");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("modlist.txt"),
            format!(
                "\u{feff}{}\r\n+High mod\r\n-Off mod\r\n*Star mod\r\n+Group_separator\r\n# comment\r\n\r\n+Unknown mod\r\n+High mod\r\n+low mod\r\n",
                storage_format::MODLIST_HEADER
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("settings.ini"),
            "[UserInterface]\r\ncollapsed_separators=\"Group, Two\", Solo\r\notherKey=keep\r\n",
        )
        .unwrap();
        let known = known(&[
            "High mod",
            "Off mod",
            "Star mod",
            "low mod",
            "Group_separator",
            "Missing mod",
            "New_separator",
        ]);
        let data = load_profile(&root, "Pack", &known).unwrap();
        assert_eq!(
            data.entries,
            vec![
                ProfileEntry::Mod {
                    id: "low mod".into(),
                    enabled: true
                },
                ProfileEntry::Separator {
                    id: "Group_separator".into()
                },
                ProfileEntry::Mod {
                    id: "Star mod".into(),
                    enabled: true
                },
                ProfileEntry::Mod {
                    id: "Off mod".into(),
                    enabled: false
                },
                ProfileEntry::Mod {
                    id: "High mod".into(),
                    enabled: true
                },
                ProfileEntry::Mod {
                    id: "Missing mod".into(),
                    enabled: false
                },
                ProfileEntry::Separator {
                    id: "New_separator".into()
                },
            ]
        );
        assert_eq!(
            data.collapsed,
            BTreeSet::from(["Group, Two".to_string(), "Solo".to_string()])
        );
        let rewritten = std::fs::read_to_string(dir.join("modlist.txt")).unwrap();
        assert!(!rewritten.contains("Unknown mod"), "{rewritten}");
        assert!(rewritten.contains("-Missing mod\r\n"), "{rewritten}");
        assert!(rewritten.ends_with("+low mod\r\n"), "{rewritten}");
        assert!(rewritten.contains("+Group_separator\r\n"));
        assert!(rewritten.contains("+New_separator\r\n"));
        let settings = std::fs::read_to_string(dir.join("settings.ini")).unwrap();
        assert!(
            settings.contains("otherKey=keep"),
            "unknown settings keys must survive: {settings}"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn load_profile_does_not_rewrite_when_already_normalized() {
        let root = temp("stable");
        let dir = root.join("Default");
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "{}\r\n+Second\r\n-First\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(dir.join("modlist.txt"), &text).unwrap();
        let data = load_profile(&root, "Default", &known(&["First", "Second"])).unwrap();
        assert_eq!(
            data.entries,
            vec![
                ProfileEntry::Mod {
                    id: "First".into(),
                    enabled: false
                },
                ProfileEntry::Mod {
                    id: "Second".into(),
                    enabled: true
                },
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("modlist.txt")).unwrap(),
            text
        );
        assert!(
            !dir.join("settings.ini").exists(),
            "loading must not invent settings.ini"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn save_profile_writes_reversed_crlf_and_only_updates_collapsed_setting() {
        let root = temp("save");
        let dir = root.join("Pack");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.ini"),
            "; keep comment\r\n[Other]\r\nx=1\r\n[userinterface]\r\ncollapsed_separators=Old\r\nkeep=yes\r\n",
        )
        .unwrap();
        let data = ProfileData {
            entries: vec![
                ProfileEntry::Mod {
                    id: "low".into(),
                    enabled: false,
                },
                ProfileEntry::Mod {
                    id: "high".into(),
                    enabled: true,
                },
                ProfileEntry::Separator {
                    id: "Group_separator".into(),
                },
            ],
            collapsed: BTreeSet::from(["Group".to_string(), "A, B".to_string()]),
        };
        save_profile(&root, "Pack", &data).unwrap();
        let modlist = std::fs::read_to_string(dir.join("modlist.txt")).unwrap();
        assert_eq!(
            modlist,
            format!(
                "{}\r\n+Group_separator\r\n+high\r\n-low\r\n",
                storage_format::MODLIST_HEADER
            )
        );
        assert!(
            !modlist.replace("\r\n", "").contains('\n'),
            "modlist must be CRLF only"
        );
        let settings = std::fs::read_to_string(dir.join("settings.ini")).unwrap();
        assert!(settings.contains("; keep comment\r\n"), "{settings}");
        assert!(settings.contains("[Other]\r\nx=1\r\n"), "{settings}");
        assert!(settings.contains("keep=yes\r\n"), "{settings}");
        let collapsed =
            storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators");
        assert_eq!(collapsed, vec!["A, B".to_string(), "Group".to_string()]);
        // Re-read through the public loader.
        let roundtrip =
            load_profile(&root, "Pack", &known(&["low", "high", "Group_separator"])).unwrap();
        assert_eq!(roundtrip, data);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn normalize_matches_exact_case_and_unambiguous_case_insensitive_only() {
        let inputs = vec![
            ProfileEntry::Mod {
                id: "modern".into(),
                enabled: true,
            },
            ProfileEntry::Mod {
                id: "MOD".into(),
                enabled: true,
            },
            ProfileEntry::Separator {
                id: "Grp_separator".into(),
            },
            ProfileEntry::Mod {
                id: "gone".into(),
                enabled: true,
            },
        ];
        // "mod" and "Mod" collide case-insensitively; an exact "MOD" does not
        // exist and the lookup is ambiguous, so that entry is dropped.
        let folders = known(&["mod", "Mod", "Group_separator", "modern"]);
        let (entries, changed) = normalize_entries(inputs.clone(), &folders);
        assert!(changed);
        assert_eq!(
            entries,
            vec![
                ProfileEntry::Mod {
                    id: "modern".into(),
                    enabled: true
                },
                ProfileEntry::Separator {
                    id: "Group_separator".into()
                },
                ProfileEntry::Mod {
                    id: "Mod".into(),
                    enabled: false
                },
                ProfileEntry::Mod {
                    id: "mod".into(),
                    enabled: false
                },
            ]
        );

        // Unique case-insensitive match is canonicalized to the exact folder.
        let (entries, changed) = normalize_entries(
            vec![ProfileEntry::Mod {
                id: "UNIQUE".into(),
                enabled: false,
            }],
            &known(&["Unique"]),
        );
        assert!(changed);
        assert_eq!(
            entries,
            vec![ProfileEntry::Mod {
                id: "Unique".into(),
                enabled: false
            }]
        );
        std::fs::remove_dir_all(temp("normalize-unused")).unwrap();
    }

    #[test]
    fn create_profile_new_and_copy_preserve_directory_contract() {
        let root = temp("create");
        ensure_default_profile(&root).unwrap();
        std::fs::write(
            root.join("Default/settings.ini"),
            "[UserInterface]\r\ncollapsed_separators=Solo\r\n",
        )
        .unwrap();
        std::fs::write(root.join("Default/extra.ini"), "keep").unwrap();
        create_profile(
            &root,
            "Fresh",
            vec![
                ProfileEntry::Mod {
                    id: "A".into(),
                    enabled: false,
                },
                ProfileEntry::Separator {
                    id: "S_separator".into(),
                },
            ],
            None,
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("Fresh/settings.ini")).unwrap(),
            ""
        );
        let loaded = load_profile(&root, "Fresh", &known(&["A", "S_separator"])).unwrap();
        assert_eq!(
            loaded.entries,
            vec![
                ProfileEntry::Mod {
                    id: "A".into(),
                    enabled: false
                },
                ProfileEntry::Separator {
                    id: "S_separator".into()
                },
            ]
        );
        create_profile(&root, "Copy", vec![], Some("Default")).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("Copy/extra.ini")).unwrap(),
            "keep"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("Copy/settings.ini")).unwrap(),
            std::fs::read_to_string(root.join("Default/settings.ini")).unwrap()
        );
        // Case-insensitive uniqueness for new profile folders.
        assert!(create_profile(&root, "fresh", vec![], None).is_err());
        assert!(create_profile(&root, "Bad/Name", vec![], None).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_profile_supports_case_only_and_rejects_collisions() {
        let root = temp("rename");
        ensure_default_profile(&root).unwrap();
        create_profile(&root, "Other", vec![], None).unwrap();
        rename_profile(&root, "Default", "default").unwrap();
        assert!(root.join("default/modlist.txt").is_file());
        assert!(root.join("Default").exists() == false);
        rename_profile(&root, "default", "My Pack").unwrap();
        assert!(root.join("My Pack/modlist.txt").is_file());
        assert!(rename_profile(&root, "My Pack", "other").is_err());
        assert!(rename_profile(&root, "My Pack", "Group_separator").is_err());
        remove_profile(&root, "My Pack").unwrap();
        assert!(!root.join("My Pack").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_profile_rejects_unicode_case_collisions() {
        let root = temp("cyrillic-create");
        ensure_default_profile(&root).unwrap();
        create_profile(&root, "Моды", vec![], None).unwrap();
        assert!(create_profile(&root, "моды", vec![], None).is_err());
        assert!(!root.join("моды").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_profile_rejects_unicode_case_collisions_and_allows_case_only_rename() {
        let root = temp("cyrillic-rename");
        ensure_default_profile(&root).unwrap();
        create_profile(&root, "Моды", vec![], None).unwrap();
        create_profile(&root, "Other", vec![], None).unwrap();
        assert!(rename_profile(&root, "Other", "моды").is_err());
        assert!(root.join("Other").is_dir());
        rename_profile(&root, "Моды", "моды").unwrap();
        assert!(root.join("моды/modlist.txt").is_file());
        assert!(!root.join("Моды").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn normalize_entries_canonicalizes_cyrillic_case_insensitively() {
        let (entries, changed) = normalize_entries(
            vec![ProfileEntry::Mod {
                id: "моды".into(),
                enabled: true,
            }],
            &known(&["Моды"]),
        );
        assert!(changed);
        assert_eq!(
            entries,
            vec![ProfileEntry::Mod {
                id: "Моды".into(),
                enabled: true
            }]
        );
    }

    #[test]
    fn update_all_modlists_rewrites_only_changed_profiles() {
        let root = temp("all");
        for name in ["A", "B"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(
                root.join(name).join("modlist.txt"),
                format!("{}\r\n-old\r\n+keep\r\n", storage_format::MODLIST_HEADER),
            )
            .unwrap();
        }
        std::fs::write(root.join("B/settings.ini"), "x=1\r\n").unwrap();
        update_all_modlists(&root, |entries| {
            let mut changed = false;
            for entry in entries.iter_mut() {
                if let ProfileEntry::Mod { id, .. } = entry {
                    if id == "old" {
                        *id = "new".into();
                        changed = true;
                    }
                }
            }
            changed
        })
        .unwrap();
        for name in ["A", "B"] {
            let text = std::fs::read_to_string(root.join(name).join("modlist.txt")).unwrap();
            assert!(
                text.contains("-new\r\n") && text.contains("+keep\r\n"),
                "{text}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(root.join("B/settings.ini")).unwrap(),
            "x=1\r\n"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn save_collapsed_writes_settings_ini_only_and_preserves_other_keys() {
        let root = temp("collapsed-save");
        ensure_default_profile(&root).unwrap();
        let dir = root.join("Default");
        let modlist_before = std::fs::read(dir.join("modlist.txt")).unwrap();
        std::fs::write(
            dir.join("settings.ini"),
            "; keep comment\r\n[Other]\r\nx=1\r\n[userinterface]\r\ncollapsed_separators=Old\r\nkeep=yes\r\n",
        )
        .unwrap();
        let collapsed = BTreeSet::from(["Group".to_string(), "A, B".to_string()]);
        save_collapsed(&root, "Default", &collapsed).unwrap();
        assert_eq!(
            std::fs::read(dir.join("modlist.txt")).unwrap(),
            modlist_before,
            "collapsed updates must not rewrite modlist.txt"
        );
        let settings = std::fs::read_to_string(dir.join("settings.ini")).unwrap();
        assert!(settings.contains("; keep comment\r\n"), "{settings}");
        assert!(settings.contains("[Other]\r\nx=1\r\n"), "{settings}");
        assert!(settings.contains("keep=yes\r\n"), "{settings}");
        assert_eq!(
            storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators"),
            vec!["A, B".to_string(), "Group".to_string()]
        );
        assert!(save_collapsed(&root, "Missing", &collapsed).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn update_all_collapsed_rewrites_only_changed_profiles() {
        let root = temp("collapsed-all");
        for (name, items) in [("A", "Group"), ("B", "Group, Solo"), ("C", "Other")] {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("modlist.txt"),
                format!("{}\r\n", storage_format::MODLIST_HEADER),
            )
            .unwrap();
            std::fs::write(
                dir.join("settings.ini"),
                format!("[UserInterface]\r\ncollapsed_separators={items}\r\notherKey=keep\r\n"),
            )
            .unwrap();
        }
        let c_before = std::fs::read(root.join("C/settings.ini")).unwrap();
        update_all_collapsed(&root, |set| {
            if set.remove("Group") {
                set.insert("Renamed".to_string());
                true
            } else {
                false
            }
        })
        .unwrap();
        for name in ["A", "B"] {
            let settings = std::fs::read_to_string(root.join(name).join("settings.ini")).unwrap();
            assert!(settings.contains("otherKey=keep"), "{name}: {settings}");
            let items =
                storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators");
            assert!(items.contains(&"Renamed".to_string()), "{name}: {items:?}");
            assert!(!items.contains(&"Group".to_string()), "{name}: {items:?}");
        }
        let b = std::fs::read_to_string(root.join("B/settings.ini")).unwrap();
        assert!(
            storage_format::ini_get_list(&b, "UserInterface", "collapsed_separators")
                .contains(&"Solo".to_string()),
            "{b}"
        );
        assert_eq!(
            std::fs::read(root.join("C/settings.ini")).unwrap(),
            c_before
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_profiles_attempts_all_files_and_returns_first_error() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp("restore-all");
        for name in ["A Blocked", "B Writable"] {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("modlist.txt"), format!("{name} original\n")).unwrap();
        }
        let mut snapshot = snapshot_profiles(&root).unwrap();
        let blocked_path = root.join("A Blocked/modlist.txt");
        if let Some(index) = snapshot
            .files
            .iter()
            .position(|file| file.path == blocked_path)
        {
            let blocked = snapshot.files.remove(index);
            snapshot.files.insert(0, blocked);
        }
        std::fs::write(root.join("A Blocked/modlist.txt"), b"changed a").unwrap();
        std::fs::write(root.join("B Writable/modlist.txt"), b"changed b").unwrap();
        std::fs::set_permissions(
            root.join("A Blocked"),
            std::fs::Permissions::from_mode(0o555),
        )
        .unwrap();
        let result = restore_profiles(&root, &snapshot);
        std::fs::set_permissions(
            root.join("A Blocked"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        assert!(result.is_err());
        assert_eq!(
            std::fs::read(root.join("B Writable/modlist.txt")).unwrap(),
            b"B Writable original\n"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_profiles_records_directory_entry_read_error_and_continues() {
        let root = temp("restore-entry-error");
        ensure_default_profile(&root).unwrap();
        let snapshot = snapshot_profiles(&root).unwrap();
        let new_dir = root.join("New");
        std::fs::create_dir_all(&new_dir).unwrap();
        std::fs::write(new_dir.join("modlist.txt"), b"x").unwrap();
        let mut first_error: Option<anyhow::Error> = None;
        let entries = vec![
            Err(std::io::Error::other("entry failed")),
            Ok(("New".to_string(), new_dir.clone())),
        ];
        cleanup_new_profile_dirs(entries.into_iter(), &snapshot, &mut first_error);
        assert!(
            first_error
                .as_ref()
                .is_some_and(|error| error.to_string().contains("entry failed")),
            "{first_error:?}"
        );
        assert!(
            !new_dir.exists(),
            "remaining new profile directories must still be cleaned"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_profiles_reports_new_directory_cleanup_failure() {
        let root = temp("restore-cleanup");
        ensure_default_profile(&root).unwrap();
        let snapshot = snapshot_profiles(&root).unwrap();
        let new_dir = root.join("New");
        std::fs::create_dir_all(&new_dir).unwrap();
        std::fs::write(new_dir.join("modlist.txt"), b"x").unwrap();
        std::fs::write(new_dir.join("keep.txt"), b"keep").unwrap();
        assert!(restore_profiles(&root, &snapshot).is_err());
        assert!(!new_dir.join("modlist.txt").exists());
        assert!(new_dir.join("keep.txt").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_profiles_removes_profile_tree_created_without_existing_root() {
        let root = temp("restore-root");
        let profiles = root.join("profiles");
        let snapshot = snapshot_profiles(&profiles).unwrap();
        ensure_default_profile(&profiles).unwrap();
        assert!(profiles.join("Default/modlist.txt").is_file());
        restore_profiles(&profiles, &snapshot).unwrap();
        assert!(!profiles.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_profiles_removes_unreadable_file_absent_from_snapshot() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp("restore-unreadable");
        ensure_default_profile(&root).unwrap();
        std::fs::remove_file(root.join("Default/settings.ini")).unwrap();
        let snapshot = snapshot_profiles(&root).unwrap();
        let settings = root.join("Default/settings.ini");
        std::fs::write(&settings, b"new").unwrap();
        std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o000)).unwrap();
        let result = restore_profiles(&root, &snapshot);
        let exists = settings.exists();
        if exists {
            std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(result.is_ok(), "{result:?}");
        assert!(!exists);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ensure_profile_absent_allows_case_variant_of_allowed_name() {
        let root = temp("absent-case");
        std::fs::create_dir_all(root.join("Моды")).unwrap();
        std::os::unix::fs::symlink(root.join("Моды"), root.join("моды")).unwrap();
        ensure_profile_absent(&root, "моды", Some("Моды")).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
