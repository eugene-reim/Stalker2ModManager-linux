//! Separator operations: creation, renaming, removal, colors, collapse state and
//! moving mods between separator groups.

use crate::ensure_no_active_run;
use crate::library;
use crate::profile_entry_id;
use crate::profiles::{self, ProfileEntry};
use crate::storage_format;
use crate::tr;
use crate::util;
use crate::Core;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) fn send_mods_to_separator_impl(
    c: &mut Core,
    ids: &[String],
    separator_id: &str,
) -> Result<()> {
    let target_exists = c.profile.entries.iter().any(|entry| {
        matches!(entry, ProfileEntry::Separator { id } if id == separator_id)
    });
    if !target_exists {
        bail!(tr!(
            "Separator not found: {separator_id}",
            "Разделитель не найден: {separator_id}",
            separator_id = separator_id
        ));
    }
    let selected: BTreeSet<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| *id != separator_id)
        .collect();
    let moved: Vec<ProfileEntry> = c
        .profile
        .entries
        .iter()
        .filter(|entry| selected.contains(profile_entry_id(entry)))
        .cloned()
        .collect();
    if moved.is_empty() {
        return Ok(());
    }
    let mut remaining: Vec<ProfileEntry> = c
        .profile
        .entries
        .iter()
        .filter(|entry| !selected.contains(profile_entry_id(entry)))
        .cloned()
        .collect();
    let target_index = remaining
        .iter()
        .position(|entry| matches!(entry, ProfileEntry::Separator { id } if id == separator_id))
        .ok_or_else(|| {
            anyhow!(tr!(
                "Separator not found: {separator_id}",
                "Разделитель не найден: {separator_id}",
                separator_id = separator_id
            ))
        })?;
    let insert_at = remaining[target_index + 1..]
        .iter()
        .position(|entry| matches!(entry, ProfileEntry::Separator { .. }))
        .map(|offset| target_index + 1 + offset)
        .unwrap_or(remaining.len());
    remaining.splice(insert_at..insert_at, moved);
    c.profile.entries = remaining;
    c.save_active_profile()?;
    c.save()?;
    Ok(())
}

fn remove_dir_all_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn with_rollback_error(primary: anyhow::Error, rollback: Result<()>) -> anyhow::Error {
    match rollback {
        Ok(()) => primary,
        Err(rollback_error) => primary.context(tr!(
            "Restoring the previous state failed: {rollback_error:#}",
            "Не удалось восстановить предыдущее состояние: {rollback_error:#}"
        )),
    }
}

fn separator_folder_from_name(name: &str) -> Result<String> {
    let display = name.trim();
    if display.is_empty() {
        bail!(tr!(
            "Separator name must not be empty",
            "Имя разделителя не должно быть пустым"
        ));
    }
    let folder = storage_format::separator_folder_name(display);
    if !storage_format::is_modlist_name_valid(&folder)
        || folder.to_ascii_lowercase().starts_with(".s2mm-")
    {
        bail!(tr!(
            "Invalid separator name: {name}",
            "Недопустимое имя разделителя: {name}",
            name = display
        ));
    }
    Ok(folder)
}

fn ensure_separator_folder_available(
    c: &Core,
    folder: &str,
    allow_id: Option<&str>,
) -> Result<()> {
    let mods_dir = c.mods_dir();
    let existing = library::existing_folder_names(&mods_dir);
    let matches_candidate = |name: &str| {
        !allow_id.is_some_and(|id| storage_format::names_equal_ignore_case(name, id))
            && storage_format::names_equal_ignore_case(name, folder)
    };
    if existing.iter().any(|entry| matches_candidate(entry))
        || c.db.mods.iter().any(|m| matches_candidate(&m.id))
    {
        bail!(tr!(
            "A library folder named “{folder}” already exists",
            "Папка библиотеки с именем «{folder}» уже существует",
            folder = folder
        ));
    }
    Ok(())
}

pub(crate) fn create_separator_impl(c: &mut Core, name: &str, above_id: Option<&str>) -> Result<()> {
    let folder = separator_folder_from_name(name)?;
    ensure_separator_folder_available(c, &folder, None)?;
    let mods_dir = c.mods_dir();
    let color = c
        .db
        .settings
        .last_separator_color
        .as_deref()
        .and_then(storage_format::hex_color_to_argb);
    let backup_dir = c.paths.data.join("meta-ini-backups");
    let root = c.profiles_root();
    let profiles_snapshot = profiles::snapshot_profiles(&root)?;
    let original_profile = c.profile.clone();
    if let Err(error) = library::create_separator_folder(&mods_dir, &folder, color, Some(&backup_dir))
    {
        let cleanup = remove_dir_all_if_exists(&mods_dir.join(&folder));
        return Err(with_rollback_error(error, cleanup));
    }
    let insert_at = above_id
        .and_then(|target| {
            c.profile
                .entries
                .iter()
                .position(|entry| profile_entry_id(entry) == target)
        })
        .unwrap_or(c.profile.entries.len());
    c.profile
        .entries
        .insert(insert_at, ProfileEntry::Separator { id: folder.clone() });
    let result = (|| -> Result<()> {
        c.save_active_profile()?;
        let known = c.known_folders();
        let active = c.db.active_profile.clone();
        for profile_name in profiles::scan_profiles(&root) {
            if profile_name == active {
                continue;
            }
            profiles::load_profile(&root, &profile_name, &known)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let restore_profiles = profiles::restore_profiles(&root, &profiles_snapshot);
        let restore_folder = remove_dir_all_if_exists(&mods_dir.join(&folder));
        c.profile = original_profile;
        return Err(with_rollback_error(error, restore_profiles.and(restore_folder)));
    }
    Ok(())
}

fn resolve_separator_dir(mods_dir: &Path, id: &str) -> Result<PathBuf> {
    if !storage_format::is_modlist_name_valid(id) || !storage_format::is_separator_folder(id) {
        bail!(tr!(
            "Invalid separator folder name",
            "Недопустимое имя папки разделителя"
        ));
    }
    let not_found = || {
        anyhow!(tr!(
            "Separator not found: {id}",
            "Разделитель не найден: {id}",
            id = id
        ))
    };
    let root = std::fs::canonicalize(mods_dir).map_err(|_| not_found())?;
    let dir = mods_dir.join(id);
    if !dir.is_dir() {
        return Err(not_found());
    }
    let resolved = std::fs::canonicalize(&dir).map_err(|_| not_found())?;
    if resolved == root || !resolved.starts_with(&root) {
        bail!(tr!(
            "Invalid separator folder name",
            "Недопустимое имя папки разделителя"
        ));
    }
    Ok(resolved)
}

pub(crate) fn rename_separator_impl(c: &mut Core, id: &str, name: &str) -> Result<()> {
    ensure_no_active_run(c)?;
    let mods_dir = c.mods_dir();
    resolve_separator_dir(&mods_dir, id)?;
    let new_folder = separator_folder_from_name(name)?;
    ensure_separator_folder_available(c, &new_folder, Some(id))?;
    if new_folder == id {
        return Ok(());
    }
    let old_display = storage_format::separator_display_name(id).to_string();
    let new_display = storage_format::separator_display_name(&new_folder).to_string();
    let old_id = id.to_string();
    let root = c.profiles_root();
    let profiles_snapshot = profiles::snapshot_profiles(&root)?;
    let original_profile = c.profile.clone();
    library::rename_separator_folder(&mods_dir, &old_id, &new_folder)?;
    let result = (|| -> Result<()> {
        profiles::update_all_modlists(&root, |entries| {
            let mut changed = false;
            for entry in entries.iter_mut() {
                if let ProfileEntry::Separator { id } = entry {
                    if id == &old_id {
                        *id = new_folder.clone();
                        changed = true;
                    }
                }
            }
            changed
        })?;
        if old_display != new_display {
            profiles::update_all_collapsed(&root, |set| {
                if set.remove(&old_display) {
                    set.insert(new_display.clone());
                    true
                } else {
                    false
                }
            })?;
        }
        c.load_active_profile()?;
        Ok(())
    })();
    if let Err(error) = result {
        let restore_profiles = profiles::restore_profiles(&root, &profiles_snapshot);
        let restore_folder =
            library::rename_separator_folder(&mods_dir, &new_folder, &old_id);
        c.profile = original_profile;
        return Err(with_rollback_error(error, restore_profiles.and(restore_folder)));
    }
    Ok(())
}

pub(crate) fn remove_separator_impl(c: &mut Core, id: &str) -> Result<()> {
    ensure_no_active_run(c)?;
    let mods_dir = c.mods_dir();
    resolve_separator_dir(&mods_dir, id)?;
    let display = storage_format::separator_display_name(id).to_string();
    let root = c.profiles_root();
    let profiles_snapshot = profiles::snapshot_profiles(&root)?;
    let original_profile = c.profile.clone();
    let separator_dir = mods_dir.join(id);
    let staged_name = format!(
        ".s2mm-separator-remove-{}_separator",
        uuid::Uuid::new_v4().simple()
    );
    let staged = mods_dir.join(&staged_name);
    util::move_path(&separator_dir, &staged).with_context(|| {
        tr!(
            "Removing separator folder {id}",
            "Удаление папки разделителя {id}",
            id = id
        )
    })?;
    let result = (|| -> Result<()> {
        profiles::update_all_modlists(&root, |entries| {
            let before = entries.len();
            entries.retain(|entry| {
                !matches!(entry, ProfileEntry::Separator { id: entry_id } if entry_id == id)
            });
            before != entries.len()
        })?;
        profiles::update_all_collapsed(&root, |set| set.remove(&display))?;
        c.load_active_profile()?;
        Ok(())
    })();
    if let Err(error) = result {
        let restore_profiles = profiles::restore_profiles(&root, &profiles_snapshot);
        let restore_folder =
            util::move_path(&staged, &separator_dir).map_err(anyhow::Error::from);
        c.profile = original_profile;
        return Err(with_rollback_error(error, restore_profiles.and(restore_folder)));
    }
    if let Err(error) = library::remove_separator_folder(&mods_dir, &staged_name) {
        c.recovery_warnings.push(tr!(
            "The removed separator folder could not be deleted: {error:#}",
            "Не удалось удалить папку удалённого разделителя: {error:#}"
        ));
    }
    Ok(())
}

pub(crate) fn set_separator_color_impl(c: &mut Core, id: &str, color: Option<&str>) -> Result<()> {
    let mods_dir = c.mods_dir();
    let separator_dir = resolve_separator_dir(&mods_dir, id)?;
    let argb = match color {
        Some(value) => Some(storage_format::hex_color_to_argb(value.trim()).ok_or_else(|| {
            anyhow!(tr!(
                "Invalid separator color: {color}",
                "Недопустимый цвет разделителя: {color}",
                color = value
            ))
        })?),
        None => None,
    };
    let meta_path = separator_dir.join("meta.ini");
    let backup_dir = c.paths.data.join("meta-ini-backups");
    if let Some(warning) =
        library::write_separator_color(&meta_path, argb, Some(&backup_dir))?
    {
        c.recovery_warnings.push(warning);
    }
    c.db.settings.last_separator_color = argb.map(storage_format::argb_to_hex_color);
    c.save()?;
    Ok(())
}

pub(crate) fn set_collapsed_impl(c: &mut Core, ids: &[String], collapsed: bool) -> Result<()> {
    let mut next = c.profile.collapsed.clone();
    for id in ids {
        if !storage_format::is_separator_folder(id) {
            continue;
        }
        let exists = c
            .profile
            .entries
            .iter()
            .any(|entry| matches!(entry, ProfileEntry::Separator { id: entry_id } if entry_id == id));
        if !exists {
            continue;
        }
        let display = storage_format::separator_display_name(id).to_string();
        if collapsed {
            next.insert(display);
        } else {
            next.remove(&display);
        }
    }
    profiles::save_collapsed(&c.profiles_root(), &c.db.active_profile, &next)?;
    c.profile.collapsed = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{ProfileData, ProfileEntry};
    use crate::*;

    fn entry(id: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": id,
            "installedAt": 0,
            "updatedAt": 0,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap()
    }

    fn mod_entry(id: &str, enabled: bool) -> ProfileEntry {
        ProfileEntry::Mod {
            id: id.into(),
            enabled,
        }
    }

    fn sep_entry(id: &str) -> ProfileEntry {
        ProfileEntry::Separator { id: id.into() }
    }

    fn fixture(label: &str) -> (PathBuf, Core) {
        let root = std::env::temp_dir().join(format!(
            "s2mm-separators-{label}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let game = root.join("game");
        std::fs::create_dir_all(game.join("Stalker2/Content/Paks")).unwrap();
        let mods = data.join("mods");
        for id in ["Mod A", "Mod B", "Mod C", "Mod D", "Mod E"] {
            let dir = mods.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("content.txt"), b"x").unwrap();
        }
        let mut core = Core {
            paths: Arc::new(Paths::new(data.clone())),
            db: Db::default(),
            profile: ProfileData::default(),
            cache: PakCache::default(),
            nexus_user: None,
            recovery_warnings: Vec::new(),
            downloads: Default::default(),
        };
        core.db.settings.game_path = Some(game.to_string_lossy().into_owned());
        core.db.settings.platform = Platform::Steam;
        for id in ["Mod A", "Mod B", "Mod C", "Mod D", "Mod E"] {
            core.db.mods.push(entry(id));
        }
        let profiles = crate::profiles::profiles_root(&data);
        crate::profiles::create_profile(&profiles, "Default", Vec::new(), None).unwrap();
        crate::profiles::save_profile(
            &profiles,
            "Default",
            &ProfileData {
                entries: vec![
                    mod_entry("Mod A", true),
                    mod_entry("Mod B", true),
                    mod_entry("Mod C", false),
                    mod_entry("Mod D", true),
                    mod_entry("Mod E", true),
                ],
                collapsed: Default::default(),
            },
        )
        .unwrap();
        core.db.active_profile = "Default".into();
        core.load_active_profile().unwrap();
        (root, core)
    }

    fn add_separator_folder(root: &Path, id: &str, color: Option<u32>) {
        let mods = root.join("data/mods");
        crate::library::create_separator_folder(&mods, id, color, None).unwrap();
    }

    fn save_active(
        core: &mut Core,
        root: &Path,
        entries: Vec<ProfileEntry>,
        collapsed: BTreeSet<String>,
    ) {
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        crate::profiles::save_profile(
            &profiles,
            "Default",
            &ProfileData {
                entries,
                collapsed,
            },
        )
        .unwrap();
        core.load_active_profile().unwrap();
    }

    fn read_profile(core: &Core, root: &Path, name: &str) -> ProfileData {
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        let known = core.known_folders();
        crate::profiles::load_profile(&profiles, name, &known).unwrap()
    }

    #[test]
    fn create_separator_places_entry_and_normalizes_other_profiles() {
        let (root, mut core) = fixture("create");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        crate::profiles::create_profile(&profiles, "Other", Vec::new(), None).unwrap();
        crate::profiles::save_profile(
            &profiles,
            "Other",
            &ProfileData {
                entries: vec![
                    mod_entry("Mod A", true),
                    mod_entry("Mod B", false),
                    mod_entry("Mod C", true),
                    mod_entry("Mod D", true),
                    mod_entry("Mod E", false),
                ],
                collapsed: Default::default(),
            },
        )
        .unwrap();
        core.db.settings.last_separator_color = Some("#112233".into());

        create_separator_impl(&mut core, "Group", Some("Mod B")).unwrap();
        let meta_path = root.join("data/mods/Group_separator/meta.ini");
        assert!(meta_path.is_file());
        let meta = std::fs::read_to_string(&meta_path).unwrap();
        assert!(meta.contains("[General]"), "{meta}");
        let color_line = meta.lines().find(|l| l.starts_with("color=")).unwrap();
        assert!(color_line.starts_with("color=@Variant("), "{meta}");
        assert!(!color_line.starts_with("color=@@"), "{meta}");
        assert_eq!(
            crate::library::separator_color(&root.join("data/mods"), "Group_separator"),
            Some(0xFF112233)
        );

        let expected_active = vec![
            mod_entry("Mod A", true),
            sep_entry("Group_separator"),
            mod_entry("Mod B", true),
            mod_entry("Mod C", false),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected_active);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected_active);
        assert_eq!(
            read_profile(&core, &root, "Other").entries,
            vec![
                mod_entry("Mod A", true),
                mod_entry("Mod B", false),
                mod_entry("Mod C", true),
                mod_entry("Mod D", true),
                mod_entry("Mod E", false),
                sep_entry("Group_separator"),
            ]
        );

        // Above id missing appends at the S2MM list end; other profiles get
        // the normalized separator appended too.
        create_separator_impl(&mut core, "Tail", Some("Missing")).unwrap();
        assert_eq!(core.profile.entries.last(), Some(&sep_entry("Tail_separator")));
        assert_eq!(
            read_profile(&core, &root, "Other").entries.last(),
            Some(&sep_entry("Tail_separator"))
        );

        assert!(create_separator_impl(&mut core, "   ", None).is_err());
        assert!(create_separator_impl(&mut core, "group", None).is_err());
        assert!(create_separator_impl(&mut core, ".s2mm-hidden", None).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_and_remove_separator_update_all_profiles_modlists_and_collapsed_lists() {
        let (root, mut core) = fixture("rename");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", Some(0xFF123456));
        std::fs::write(
            root.join("data/mods/Group_separator/meta.ini"),
            "[General]\r\nkeep=1\r\n",
        )
        .unwrap();
        crate::library::write_separator_color(
            &root.join("data/mods/Group_separator/meta.ini"),
            Some(0xFF123456),
            None,
        )
        .unwrap();
        crate::profiles::create_profile(&profiles, "Other", Vec::new(), None).unwrap();
        std::fs::write(
            profiles.join("Default/settings.ini"),
            "[Other]\r\nx=1\r\n[UserInterface]\r\ncollapsed_separators=Group\r\nkeep=yes\r\n",
        )
        .unwrap();
        std::fs::write(
            profiles.join("Other/settings.ini"),
            "[UserInterface]\r\ncollapsed_separators=Group, Solo\r\nkeep=other\r\n",
        )
        .unwrap();
        let default_entries = vec![
            mod_entry("Mod D", true),
            mod_entry("Mod A", true),
            sep_entry("Group_separator"),
            mod_entry("Mod B", false),
            mod_entry("Mod C", true),
            mod_entry("Mod E", true),
        ];
        let other_entries = vec![
            mod_entry("Mod E", true),
            sep_entry("Group_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod A", false),
            mod_entry("Mod B", true),
            mod_entry("Mod C", true),
        ];
        crate::profiles::save_profile(
            &profiles,
            "Default",
            &ProfileData {
                entries: default_entries.clone(),
                collapsed: BTreeSet::from(["Group".to_string()]),
            },
        )
        .unwrap();
        crate::profiles::save_profile(
            &profiles,
            "Other",
            &ProfileData {
                entries: other_entries.clone(),
                collapsed: BTreeSet::from(["Group".to_string(), "Solo".to_string()]),
            },
        )
        .unwrap();
        core.load_active_profile().unwrap();

        rename_separator_impl(&mut core, "Group_separator", "Renamed Group").unwrap();
        assert!(!root.join("data/mods/Group_separator").exists());
        assert!(root
            .join("data/mods/Renamed Group_separator/meta.ini")
            .is_file());
        assert_eq!(
            crate::library::separator_color(&root.join("data/mods"), "Renamed Group_separator"),
            Some(0xFF123456)
        );
        let meta = std::fs::read_to_string(
            root.join("data/mods/Renamed Group_separator/meta.ini"),
        )
        .unwrap();
        assert!(meta.contains("keep=1"), "{meta}");
        assert_eq!(
            read_profile(&core, &root, "Default").entries,
            vec![
                mod_entry("Mod D", true),
                mod_entry("Mod A", true),
                sep_entry("Renamed Group_separator"),
                mod_entry("Mod B", false),
                mod_entry("Mod C", true),
                mod_entry("Mod E", true),
            ]
        );
        assert_eq!(
            read_profile(&core, &root, "Other").entries,
            vec![
                mod_entry("Mod E", true),
                sep_entry("Renamed Group_separator"),
                mod_entry("Mod D", true),
                mod_entry("Mod A", false),
                mod_entry("Mod B", true),
                mod_entry("Mod C", true),
            ]
        );
        let default_settings =
            std::fs::read_to_string(profiles.join("Default/settings.ini")).unwrap();
        assert!(default_settings.contains("keep=yes"), "{default_settings}");
        assert!(default_settings.contains("[Other]\r\nx=1"), "{default_settings}");
        assert_eq!(
            storage_format::ini_get_list(&default_settings, "UserInterface", "collapsed_separators"),
            vec!["Renamed Group".to_string()]
        );
        let other_settings =
            std::fs::read_to_string(profiles.join("Other/settings.ini")).unwrap();
        assert!(other_settings.contains("keep=other"), "{other_settings}");
        assert_eq!(
            storage_format::ini_get_list(&other_settings, "UserInterface", "collapsed_separators"),
            vec!["Renamed Group".to_string(), "Solo".to_string()]
        );

        // Case-only rename works and updates collapsed display names in every profile.
        rename_separator_impl(&mut core, "Renamed Group_separator", "renamed group").unwrap();
        assert!(root.join("data/mods/renamed group_separator").is_dir());
        assert!(!root.join("data/mods/Renamed Group_separator").exists());
        assert_eq!(
            read_profile(&core, &root, "Other").entries[1],
            sep_entry("renamed group_separator")
        );
        let other_settings =
            std::fs::read_to_string(profiles.join("Other/settings.ini")).unwrap();
        assert_eq!(
            storage_format::ini_get_list(&other_settings, "UserInterface", "collapsed_separators"),
            vec!["Solo".to_string(), "renamed group".to_string()]
        );

        // Duplicate separator names are case-insensitively rejected.
        add_separator_folder(&root, "Other_separator", None);
        assert!(rename_separator_impl(&mut core, "renamed group_separator", "other").is_err());
        assert!(root.join("data/mods/renamed group_separator").is_dir());
        assert!(rename_separator_impl(&mut core, "Mod A", "Nope").is_err());
        assert!(rename_separator_impl(&mut core, "Missing_separator", "Nope").is_err());
        std::fs::remove_dir_all(root.join("data/mods/Other_separator")).unwrap();

        remove_separator_impl(&mut core, "renamed group_separator").unwrap();
        assert!(!root.join("data/mods/renamed group_separator").exists());
        assert_eq!(
            read_profile(&core, &root, "Default").entries,
            vec![
                mod_entry("Mod D", true),
                mod_entry("Mod A", true),
                mod_entry("Mod B", false),
                mod_entry("Mod C", true),
                mod_entry("Mod E", true),
            ]
        );
        assert_eq!(
            read_profile(&core, &root, "Other").entries,
            vec![
                mod_entry("Mod E", true),
                mod_entry("Mod D", true),
                mod_entry("Mod A", false),
                mod_entry("Mod B", true),
                mod_entry("Mod C", true),
            ]
        );
        let default_settings =
            std::fs::read_to_string(profiles.join("Default/settings.ini")).unwrap();
        assert!(default_settings.contains("keep=yes"), "{default_settings}");
        assert!(
            !storage_format::ini_get_list(&default_settings, "UserInterface", "collapsed_separators")
                .contains(&"renamed group".to_string()),
            "{default_settings}"
        );
        let other_settings =
            std::fs::read_to_string(profiles.join("Other/settings.ini")).unwrap();
        assert_eq!(
            storage_format::ini_get_list(&other_settings, "UserInterface", "collapsed_separators"),
            vec!["Solo".to_string()]
        );
        assert!(other_settings.contains("keep=other"), "{other_settings}");
        assert!(remove_separator_impl(&mut core, "Mod A").is_err());
        assert!(remove_separator_impl(&mut core, "Missing_separator").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separator_collisions_and_case_only_rename_use_unicode_lowercase() {
        let (root, mut core) = fixture("cyrillic");
        add_separator_folder(&root, "Группа_separator", None);
        assert!(create_separator_impl(&mut core, "ГРУППА", None).is_err());
        assert!(!root.join("data/mods/ГРУППА_separator").exists());
        add_separator_folder(&root, "Другое_separator", None);
        assert!(rename_separator_impl(&mut core, "Другое_separator", "ГРУППА").is_err());
        assert!(root.join("data/mods/Другое_separator").is_dir());
        assert!(!root.join("data/mods/ГРУППА_separator").exists());

        rename_separator_impl(&mut core, "Группа_separator", "группа").unwrap();
        assert!(root.join("data/mods/группа_separator").is_dir());
        assert!(!root.join("data/mods/Группа_separator").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn set_separator_color_roundtrips_hex_preserves_meta_and_tracks_last_color() {
        let (root, mut core) = fixture("color");
        let meta_path = root.join("data/mods/Group_separator/meta.ini");
        std::fs::create_dir_all(meta_path.parent().unwrap()).unwrap();
        std::fs::write(&meta_path, "[General]\r\nkeep=1\r\n[Other]\r\nx=1\r\n").unwrap();
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group_separator"),
                mod_entry("Mod B", true),
            ],
            Default::default(),
        );

        set_separator_color_impl(&mut core, "Group_separator", Some("#112233")).unwrap();
        let text = std::fs::read_to_string(&meta_path).unwrap();
        assert!(text.contains("keep=1"), "{text}");
        assert!(text.contains("[Other]\r\nx=1"), "{text}");
        let color_line = text.lines().find(|l| l.starts_with("color=")).unwrap();
        assert!(color_line.starts_with("color=@Variant("), "{color_line}");
        assert!(!color_line.starts_with("color=@@"), "{color_line}");
        assert_eq!(
            crate::library::read_meta(&meta_path).color,
            Some(0xFF112233)
        );
        assert_eq!(
            core.db.settings.last_separator_color.as_deref(),
            Some("#112233")
        );
        let state = core.state_view();
        let separator = state
            .entries
            .iter()
            .find_map(|entry| match entry {
                ListEntry::Separator { color, .. } => Some(color.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(separator.as_deref(), Some("#112233"));

        set_separator_color_impl(&mut core, "Group_separator", Some("#11223380")).unwrap();
        assert_eq!(
            crate::library::read_meta(&meta_path).color,
            Some(0x80112233)
        );
        assert_eq!(
            core.db.settings.last_separator_color.as_deref(),
            Some("#11223380")
        );

        let before_invalid = std::fs::read(&meta_path).unwrap();
        assert!(set_separator_color_impl(&mut core, "Group_separator", Some("red")).is_err());
        assert_eq!(std::fs::read(&meta_path).unwrap(), before_invalid);
        assert_eq!(
            core.db.settings.last_separator_color.as_deref(),
            Some("#11223380")
        );
        assert!(set_separator_color_impl(&mut core, "Missing_separator", Some("#112233")).is_err());

        set_separator_color_impl(&mut core, "Group_separator", None).unwrap();
        let reset = std::fs::read_to_string(&meta_path).unwrap();
        assert!(!reset.contains("color="), "{reset}");
        assert!(reset.contains("keep=1"), "{reset}");
        assert_eq!(core.db.settings.last_separator_color, None);
        let state = core.state_view();
        let separator = state
            .entries
            .iter()
            .find_map(|entry| match entry {
                ListEntry::Separator { color, .. } => Some(color.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(separator, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn set_enabled_skips_separator_ids_and_keeps_plus_modlist_lines() {
        let (root, mut core) = fixture("set-enabled");
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group_separator"),
                mod_entry("Mod B", true),
            ],
            Default::default(),
        );

        set_enabled_impl(
            &mut core,
            &["Mod A".into(), "Group_separator".into()],
            false,
        )
        .unwrap();
        let expected = vec![
            mod_entry("Mod A", false),
            sep_entry("Group_separator"),
            mod_entry("Mod B", true),
            mod_entry("Mod C", false),
            mod_entry("Mod D", false),
            mod_entry("Mod E", false),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);
        let modlist = std::fs::read_to_string(root.join("data/profiles/Default/modlist.txt"))
            .unwrap();
        assert!(modlist.contains("+Group_separator\r\n"), "{modlist}");
        assert!(!modlist.contains("-Group_separator"), "{modlist}");
        assert!(modlist.contains("-Mod A\r\n"), "{modlist}");

        set_enabled_impl(&mut core, &["Group_separator".into()], false).unwrap();
        assert_eq!(core.profile.entries, expected);
        assert_eq!(
            std::fs::read_to_string(root.join("data/profiles/Default/modlist.txt")).unwrap(),
            modlist
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn set_collapsed_writes_settings_ini_only_and_ignores_non_separator_ids() {
        let (root, mut core) = fixture("collapsed");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", None);
        add_separator_folder(&root, "Second_separator", None);
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group_separator"),
                mod_entry("Mod B", true),
                sep_entry("Second_separator"),
                mod_entry("Mod C", false),
            ],
            Default::default(),
        );
        std::fs::write(
            profiles.join("Default/settings.ini"),
            "[Other]\r\nx=1\r\n[UserInterface]\r\nkeep=yes\r\n",
        )
        .unwrap();
        let modlist_before = std::fs::read(profiles.join("Default/modlist.txt")).unwrap();

        set_collapsed_impl(
            &mut core,
            &[
                "Group_separator".into(),
                "Second_separator".into(),
                "Mod A".into(),
                "Unknown_separator".into(),
            ],
            true,
        )
        .unwrap();
        assert_eq!(core.profile.collapsed, BTreeSet::from(["Group".to_string(), "Second".to_string()]));
        assert_eq!(
            std::fs::read(profiles.join("Default/modlist.txt")).unwrap(),
            modlist_before,
            "set_collapsed must not rewrite modlist.txt"
        );
        let settings = std::fs::read_to_string(profiles.join("Default/settings.ini")).unwrap();
        assert!(settings.contains("[Other]\r\nx=1"), "{settings}");
        assert!(settings.contains("keep=yes"), "{settings}");
        assert_eq!(
            storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators"),
            vec!["Group".to_string(), "Second".to_string()]
        );
        let state = core.state_view();
        let collapsed: Vec<bool> = state
            .entries
            .iter()
            .filter_map(|entry| match entry {
                ListEntry::Separator { collapsed, .. } => Some(*collapsed),
                _ => None,
            })
            .collect();
        assert_eq!(collapsed, vec![true, true]);

        set_collapsed_impl(&mut core, &["Group_separator".into()], false).unwrap();
        assert_eq!(core.profile.collapsed, BTreeSet::from(["Second".to_string()]));
        assert_eq!(
            std::fs::read(profiles.join("Default/modlist.txt")).unwrap(),
            modlist_before
        );
        let settings = std::fs::read_to_string(profiles.join("Default/settings.ini")).unwrap();
        assert_eq!(
            storage_format::ini_get_list(&settings, "UserInterface", "collapsed_separators"),
            vec!["Second".to_string()]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn send_mods_to_separator_appends_to_group_end_preserving_relative_order() {
        let (root, mut core) = fixture("send");
        add_separator_folder(&root, "Group One_separator", None);
        add_separator_folder(&root, "Group Two_separator", None);
        let entries = vec![
            mod_entry("Mod A", true),
            sep_entry("Group One_separator"),
            mod_entry("Mod B", false),
            mod_entry("Mod C", true),
            sep_entry("Group Two_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        save_active(&mut core, &root, entries, Default::default());

        send_mods_to_separator_impl(
            &mut core,
            &["Mod C".into(), "Mod A".into()],
            "Group One_separator",
        )
        .unwrap();
        let expected = vec![
            sep_entry("Group One_separator"),
            mod_entry("Mod B", false),
            mod_entry("Mod A", true),
            mod_entry("Mod C", true),
            sep_entry("Group Two_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);

        send_mods_to_separator_impl(
            &mut core,
            &[
                "Mod E".into(),
                "Mod A".into(),
                "Group One_separator".into(),
                "Unknown".into(),
            ],
            "Group Two_separator",
        )
        .unwrap();
        let expected = vec![
            mod_entry("Mod B", false),
            mod_entry("Mod C", true),
            sep_entry("Group Two_separator"),
            mod_entry("Mod D", true),
            sep_entry("Group One_separator"),
            mod_entry("Mod A", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);

        assert!(send_mods_to_separator_impl(&mut core, &["Mod B".into()], "Mod A").is_err());
        assert!(send_mods_to_separator_impl(&mut core, &["Mod B".into()], "Missing_separator").is_err());
        assert_eq!(core.profile.entries, expected);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn send_moves_selected_separators_to_target_group_end_and_ignores_target_itself() {
        let (root, mut core) = fixture("send-separators");
        add_separator_folder(&root, "Group One_separator", None);
        add_separator_folder(&root, "Group Two_separator", None);
        add_separator_folder(&root, "Group Three_separator", None);
        let entries = vec![
            mod_entry("Mod A", true),
            sep_entry("Group One_separator"),
            mod_entry("Mod B", true),
            sep_entry("Group Two_separator"),
            mod_entry("Mod C", true),
            sep_entry("Group Three_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        save_active(&mut core, &root, entries, Default::default());

        send_mods_to_separator_impl(
            &mut core,
            &["Group Three_separator".into(), "Mod C".into()],
            "Group One_separator",
        )
        .unwrap();
        let expected = vec![
            mod_entry("Mod A", true),
            sep_entry("Group One_separator"),
            mod_entry("Mod B", true),
            mod_entry("Mod C", true),
            sep_entry("Group Three_separator"),
            sep_entry("Group Two_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);
        let modlist =
            std::fs::read_to_string(root.join("data/profiles/Default/modlist.txt")).unwrap();
        assert!(modlist.contains("+Group Three_separator\r\n"), "{modlist}");

        send_mods_to_separator_impl(
            &mut core,
            &["Group One_separator".into(), "Mod A".into()],
            "Group One_separator",
        )
        .unwrap();
        let expected = vec![
            sep_entry("Group One_separator"),
            mod_entry("Mod B", true),
            mod_entry("Mod C", true),
            mod_entry("Mod A", true),
            sep_entry("Group Three_separator"),
            sep_entry("Group Two_separator"),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);

        send_mods_to_separator_impl(
            &mut core,
            &["Group One_separator".into()],
            "Group One_separator",
        )
        .unwrap();
        assert_eq!(core.profile.entries, expected);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reorder_entries_reorders_mods_and_separators_and_appends_missing() {
        let (root, mut core) = fixture("reorder");
        add_separator_folder(&root, "Group One_separator", None);
        add_separator_folder(&root, "Group Two_separator", None);
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group One_separator"),
                mod_entry("Mod B", false),
                sep_entry("Group Two_separator"),
                mod_entry("Mod C", true),
                mod_entry("Mod D", true),
                mod_entry("Mod E", true),
            ],
            Default::default(),
        );

        reorder_entries_impl(
            &mut core,
            &[
                "Mod C".into(),
                "Unknown".into(),
                "Group Two_separator".into(),
                "Mod A".into(),
                "Mod A".into(),
            ],
        )
        .unwrap();
        let expected = vec![
            mod_entry("Mod C", true),
            sep_entry("Group Two_separator"),
            mod_entry("Mod A", true),
            sep_entry("Group One_separator"),
            mod_entry("Mod B", false),
            mod_entry("Mod D", true),
            mod_entry("Mod E", true),
        ];
        assert_eq!(core.profile.entries, expected);
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);
        let modlist = std::fs::read_to_string(root.join("data/profiles/Default/modlist.txt")).unwrap();
        assert!(modlist.ends_with("+Mod C\r\n"), "{modlist}");
        assert!(modlist.contains("-Mod B\r\n"), "{modlist}");
        assert!(modlist.contains("+Group Two_separator\r\n"), "{modlist}");

        let state = core.state_view();
        let priorities: Vec<(String, usize, bool)> = state
            .mods
            .iter()
            .map(|view| (view.entry.id.clone(), view.priority, view.enabled))
            .collect();
        assert_eq!(
            priorities,
            vec![
                ("Mod C".to_string(), 1, true),
                ("Mod A".to_string(), 3, true),
                ("Mod B".to_string(), 5, false),
                ("Mod D".to_string(), 6, true),
                ("Mod E".to_string(), 7, true),
            ]
        );
        assert_eq!(state.entries, vec![
            ListEntry::Mod { id: "Mod C".into(), priority: 1 },
            ListEntry::Separator {
                id: "Group Two_separator".into(),
                name: "Group Two".into(),
                color: None,
                collapsed: false,
                priority: 2,
            },
            ListEntry::Mod { id: "Mod A".into(), priority: 3 },
            ListEntry::Separator {
                id: "Group One_separator".into(),
                name: "Group One".into(),
                color: None,
                collapsed: false,
                priority: 4,
            },
            ListEntry::Mod { id: "Mod B".into(), priority: 5 },
            ListEntry::Mod { id: "Mod D".into(), priority: 6 },
            ListEntry::Mod { id: "Mod E".into(), priority: 7 },
        ]);

        reorder_entries_impl(&mut core, &["Only Unknown".into()]).unwrap();
        assert_eq!(core.profile.entries, expected);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn attach_generated_rename_updates_pending_download_replace() {
        let (root, mut core) = fixture("attach-download");
        let layout_base = crate::model::FileMap {
            src: "content.txt".into(),
            dest: "Stalker2/Content/Paks/~mods/Same_P.pak".into(),
            priority: 0,
        };
        for id in ["Mod A", "Mod B"] {
            core.db.find_mod_mut(id).unwrap().layout.base = vec![layout_base.clone()];
        }
        let download = Download {
            id: "d1".into(),
            file_name: "x.zip".into(),
            mod_id: 0,
            file_id: 0,
            mod_name: None,
            version: None,
            received: 0,
            total: None,
            state: "done".into(),
            error: None,
            path: "x".into(),
            started_at: 0,
            meta: None,
            replace: Some("Mod B".into()),
        };
        let shared_downloads = Arc::new(Mutex::new(vec![download.clone()]));
        core.downloads = shared_downloads.clone();
        write_json(&root.join("data/downloads.json"), &vec![download]).unwrap();
        let app = AppCore {
            core: Arc::new(Mutex::new(core)),
            paths: Arc::new(Paths::new(root.join("data"))),
            downloads: shared_downloads,
            staging_watch: Arc::new(AtomicBool::new(false)),
            staging_process: Default::default(),
        };
        {
            let mut core = app.lock();
            attach_generated_impl(&mut core, "Mod B", "Mod A").unwrap();
        }
        assert!(root.join("data/mods/Mod A - patch").is_dir());
        let memory = app.downloads.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(memory[0].replace.as_deref(), Some("Mod A - patch"));
        drop(memory);
        let downloads: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("data/downloads.json")).unwrap())
                .unwrap();
        assert_eq!(downloads[0]["replace"], "Mod A - patch");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rescan_clears_generated_from_when_base_mod_is_missing() {
        let (root, mut core) = fixture("rescan-link");
        std::fs::remove_dir_all(root.join("data/mods/Mod A")).unwrap();
        core.db.find_mod_mut("Mod B").unwrap().generated_from = Some("Mod A".into());
        rescan_state_impl(&mut core).unwrap();
        assert!(core.db.find_mod("Mod A").is_none());
        assert_eq!(core.db.find_mod("Mod B").unwrap().generated_from, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rescan_state_adopts_folders_separators_and_normalizes_profiles() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-separators-rescan-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let game = root.join("game");
        std::fs::create_dir_all(game.join("Stalker2/Content/Paks")).unwrap();
        let mods = data.join("mods");
        let adopted = mods.join("Adopted Mod");
        std::fs::create_dir_all(&adopted).unwrap();
        std::fs::write(adopted.join("Adopted_P.pak"), b"pak").unwrap();
        std::fs::write(
            adopted.join("meta.ini"),
            "[General]\r\nmodid=55\r\nversion=2.0\r\nauthor=Jane\r\nnotes=Note\r\ninstallationFile=A.zip\r\n",
        )
        .unwrap();
        crate::library::create_separator_folder(&mods, "Fresh_separator", Some(0xFF00AA00), None)
            .unwrap();
        let mut core = Core {
            paths: Arc::new(Paths::new(data.clone())),
            db: Db::default(),
            profile: ProfileData::default(),
            cache: PakCache::default(),
            nexus_user: None,
            recovery_warnings: Vec::new(),
            downloads: Default::default(),
        };
        core.db.settings.game_path = Some(game.to_string_lossy().into_owned());
        core.db.settings.platform = Platform::Steam;
        let profiles = crate::profiles::profiles_root(&data);
        for name in ["Default", "Other"] {
            crate::profiles::create_profile(&profiles, name, Vec::new(), None).unwrap();
        }
        std::fs::write(
            profiles.join("Default/modlist.txt"),
            format!("{}\n+Unknown\n-Also Gone\n", storage_format::MODLIST_HEADER),
        )
        .unwrap();
        std::fs::write(
            profiles.join("Other/modlist.txt"),
            format!("{}\n", storage_format::MODLIST_HEADER),
        )
        .unwrap();
        core.db.active_profile = "Default".into();
        core.load_active_profile().unwrap();

        rescan_state_impl(&mut core).unwrap();
        assert_eq!(core.db.mods.len(), 1);
        let adopted_entry = &core.db.mods[0];
        assert_eq!(adopted_entry.id, "Adopted Mod");
        assert_eq!(adopted_entry.name, "Adopted Mod");
        assert_eq!(adopted_entry.version.as_deref(), Some("2.0"));
        assert_eq!(adopted_entry.author.as_deref(), Some("Jane"));
        assert_eq!(adopted_entry.notes, "Note");
        assert_eq!(adopted_entry.archive_name.as_deref(), Some("A.zip"));
        assert_eq!(adopted_entry.nexus.as_ref().map(|n| n.mod_id), Some(55));

        let expected = vec![mod_entry("Adopted Mod", false), sep_entry("Fresh_separator")];
        assert_eq!(read_profile(&core, &root, "Default").entries, expected);
        assert_eq!(read_profile(&core, &root, "Other").entries, expected);
        let state = core.state_view();
        assert_eq!(state.entries, vec![
            ListEntry::Mod { id: "Adopted Mod".into(), priority: 1 },
            ListEntry::Separator {
                id: "Fresh_separator".into(),
                name: "Fresh".into(),
                color: Some("#00aa00".into()),
                collapsed: false,
                priority: 2,
            },
        ]);
        assert_eq!(state.mods.len(), 1);
        assert_eq!(state.mods[0].priority, 1);
        assert!(!state.mods[0].enabled);

        // A second rescan merges updated meta and keeps normalized profiles unchanged.
        let modlist_before = std::fs::read(profiles.join("Default/modlist.txt")).unwrap();
        std::fs::write(
            adopted.join("meta.ini"),
            "[General]\r\nmodid=55\r\nversion=3.0\r\nauthor=Jane\r\nnotes=Merged\r\ninstallationFile=A.zip\r\n",
        )
        .unwrap();
        rescan_state_impl(&mut core).unwrap();
        assert_eq!(core.db.mods[0].version.as_deref(), Some("3.0"));
        assert_eq!(core.db.mods[0].notes, "Merged");
        assert_eq!(
            std::fs::read(profiles.join("Default/modlist.txt")).unwrap(),
            modlist_before
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn state_view_exposes_ordered_entries_with_color_and_collapsed() {
        let (root, mut core) = fixture("state-view");
        add_separator_folder(&root, "Group_separator", Some(0xFF112233));
        add_separator_folder(&root, "Plain_separator", None);
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group_separator"),
                mod_entry("Mod B", false),
                sep_entry("Plain_separator"),
                mod_entry("Mod C", true),
            ],
            BTreeSet::from(["Group".to_string()]),
        );
        let state = core.state_view();
        let entries = serde_json::to_value(&state.entries).unwrap();
        assert_eq!(
            entries,
            serde_json::json!([
                { "kind": "mod", "id": "Mod A", "priority": 1 },
                { "kind": "separator", "id": "Group_separator", "name": "Group", "color": "#112233", "collapsed": true, "priority": 2 },
                { "kind": "mod", "id": "Mod B", "priority": 3 },
                { "kind": "separator", "id": "Plain_separator", "name": "Plain", "color": null, "collapsed": false, "priority": 4 },
                { "kind": "mod", "id": "Mod C", "priority": 5 },
                { "kind": "mod", "id": "Mod D", "priority": 6 },
                { "kind": "mod", "id": "Mod E", "priority": 7 }
            ])
        );
        let mods: Vec<(String, usize, bool)> = state
            .mods
            .iter()
            .map(|view| (view.entry.id.clone(), view.priority, view.enabled))
            .collect();
        assert_eq!(
            mods,
            vec![
                ("Mod A".to_string(), 1, true),
                ("Mod B".to_string(), 3, false),
                ("Mod C".to_string(), 5, true),
                ("Mod D".to_string(), 6, false),
                ("Mod E".to_string(), 7, false),
            ]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separator_path_operations_reject_active_runs_with_localized_error() {
        let (root, mut core) = fixture("guard");
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![mod_entry("Mod A", true), sep_entry("Group_separator")],
            Default::default(),
        );
        let staging = crate::staging::state::Staging::new(
            &core.paths.data,
            &core.paths.overwrite,
        );
        staging.begin_vfs(&root.join("game")).unwrap();
        for error in [
            rename_separator_impl(&mut core, "Group_separator", "New Group").unwrap_err(),
            remove_separator_impl(&mut core, "Group_separator").unwrap_err(),
            rescan_state_impl(&mut core).unwrap_err(),
        ] {
            let message = format!("{error:#}");
            assert!(
                message.contains("Stop the running game or tool"),
                "{message}"
            );
        }
        assert!(root.join("data/mods/Group_separator").is_dir());
        let _ = std::fs::remove_file(&staging.paths.run);
        let _ = std::fs::remove_file(&staging.paths.lock);

        let error = ensure_no_active_run_with(&core, || true).unwrap_err();
        assert!(
            format!("{error:#}").contains("Stop the running game or tool"),
            "{error:#}"
        );
        ensure_no_active_run_with(&core, || false).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separator_commands_reject_absolute_traversal_and_non_separator_ids() {
        let (root, mut core) = fixture("path-validation");
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![
                mod_entry("Mod A", true),
                sep_entry("Group_separator"),
                mod_entry("Mod B", true),
            ],
            Default::default(),
        );

        let outside = root.join("outside_separator");
        std::fs::create_dir_all(&outside).unwrap();
        let outside_meta = outside.join("meta.ini");
        std::fs::write(&outside_meta, "[General]\r\nkeep=outside\r\n").unwrap();
        let absolute = outside.to_string_lossy().into_owned();

        let traversal_dir = root.join("data/outside_separator");
        std::fs::create_dir_all(&traversal_dir).unwrap();
        let traversal_meta = traversal_dir.join("meta.ini");
        std::fs::write(&traversal_meta, "[General]\r\nkeep=traversal\r\n").unwrap();
        let traversal = "../outside_separator".to_string();

        let symlink_id = "Link_separator";
        std::os::unix::fs::symlink(&outside, root.join("data/mods").join(symlink_id)).unwrap();

        for id in [absolute.as_str(), traversal.as_str(), symlink_id, "Mod A", "Group"] {
            assert!(
                set_separator_color_impl(&mut core, id, Some("#112233")).is_err(),
                "set_separator_color accepted invalid id {id}"
            );
            assert!(
                rename_separator_impl(&mut core, id, "Renamed").is_err(),
                "rename_separator accepted invalid id {id}"
            );
            assert!(
                remove_separator_impl(&mut core, id).is_err(),
                "remove_separator accepted invalid id {id}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(&outside_meta).unwrap(),
            "[General]\r\nkeep=outside\r\n"
        );
        assert_eq!(
            std::fs::read_to_string(&traversal_meta).unwrap(),
            "[General]\r\nkeep=traversal\r\n"
        );
        assert!(outside.is_dir());
        assert!(traversal_dir.is_dir());
        assert!(root.join("data/mods/Mod A").is_dir());
        assert!(root.join("data/mods/Group_separator").is_dir());
        assert!(!root.join("data/mods/Renamed_separator").exists());
        assert_eq!(core.db.settings.last_separator_color, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn update_mod_rollback_restores_recovery_snapshot_after_primary_write_failure() {
        let (root, mut core) = fixture("update-rollback");
        let data = root.join("data");
        let library = data.join("mods");
        let original_meta_path = library.join("Mod A/meta.ini");
        let original_meta = "[General]\r\nversion=1.0\r\nnotes=old\r\n";
        std::fs::write(&original_meta_path, original_meta).unwrap();
        {
            let mod_a = core.db.mods.iter_mut().find(|m| m.id == "Mod A").unwrap();
            mod_a.version = Some("1.0".into());
            mod_a.notes = "old".into();
            mod_a.summary = Some("original summary".into());
            mod_a.installed_at = 1234;
            mod_a.updated_at = 1234;
        }
        core.save().unwrap();

        std::fs::remove_file(data.join("state.json")).unwrap();
        std::fs::create_dir(data.join("state.json")).unwrap();

        let patch = ModPatch {
            name: Some("Renamed Mod".into()),
            version: Some("9.9".into()),
            notes: Some("new".into()),
            category: Some("New Category".into()),
            nexus_mod_id: None,
            excluded_files: None,
            dll_targets: None,
            forced_files: None,
            forced_dirs: None,
        };
        assert!(update_mod_impl(&mut core, "Mod A", patch).is_err());

        assert!(library.join("Mod A/content.txt").is_file());
        assert!(!library.join("Renamed Mod").exists());
        assert_eq!(
            std::fs::read_to_string(&original_meta_path).unwrap(),
            original_meta
        );

        std::fs::remove_dir(data.join("state.json")).unwrap();
        let (restored, _) = crate::persistence::load(&data, &library).unwrap();
        let mod_a = restored
            .find_mod("Mod A")
            .expect("original mod ID must survive rollback");
        assert_eq!(mod_a.name, "Mod A");
        assert_eq!(mod_a.version.as_deref(), Some("1.0"));
        assert_eq!(mod_a.notes, "old");
        assert_eq!(mod_a.summary.as_deref(), Some("original summary"));
        assert_eq!(mod_a.installed_at, 1234);
        assert_eq!(mod_a.updated_at, 1234);
        assert!(restored.find_mod("Renamed Mod").is_none());
        assert_eq!(std::fs::read(library.join("Mod A/content.txt")).unwrap(), b"x");
        assert_eq!(
            std::fs::read_to_string(&original_meta_path).unwrap(),
            original_meta
        );
        let modlist = std::fs::read_to_string(data.join("profiles/Default/modlist.txt")).unwrap();
        assert!(modlist.contains("+Mod A\r\n"), "{modlist}");
        assert!(!modlist.contains("Renamed Mod"), "{modlist}");
        std::fs::remove_dir_all(root).unwrap();
    }

    fn set_read_only(path: &Path, read_only: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if read_only { 0o555 } else { 0o755 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn create_separator_rollback_restores_profiles_and_folder_on_normalization_failure() {
        let (root, mut core) = fixture("create-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        crate::profiles::create_profile(&profiles, "A Other", Vec::new(), None).unwrap();
        let other_modlist = format!(
            "{}\r\n# keep comment\r\n+Ghost\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("A Other/modlist.txt"), &other_modlist).unwrap();
        crate::profiles::create_profile(&profiles, "Z Blocked", Vec::new(), None).unwrap();
        let blocked_modlist = format!("{}\r\n+Mod A\r\n", storage_format::MODLIST_HEADER);
        std::fs::write(profiles.join("Z Blocked/modlist.txt"), &blocked_modlist).unwrap();
        let default_modlist = format!(
            "{}\r\n# keep active comment\r\n+Mod E\r\n+Mod D\r\n+Mod C\r\n+Mod B\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("Default/modlist.txt"), &default_modlist).unwrap();
        let original_entries = core.profile.entries.clone();
        let original_collapsed = core.profile.collapsed.clone();
        set_read_only(&profiles.join("Z Blocked"), true);

        assert!(create_separator_impl(&mut core, "Fresh", None).is_err());
        set_read_only(&profiles.join("Z Blocked"), false);

        assert!(!root.join("data/mods/Fresh_separator").exists());
        assert_eq!(
            std::fs::read_to_string(profiles.join("A Other/modlist.txt")).unwrap(),
            other_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("Z Blocked/modlist.txt")).unwrap(),
            blocked_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("Default/modlist.txt")).unwrap(),
            default_modlist
        );
        assert_eq!(core.profile.entries, original_entries);
        assert_eq!(core.profile.collapsed, original_collapsed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rename_separator_rollback_restores_profile_files_on_update_failure() {
        let (root, mut core) = fixture("rename-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![mod_entry("Mod A", true), sep_entry("Group_separator")],
            Default::default(),
        );
        let default_modlist = format!(
            "{}\r\n# keep default comment\r\n+Group_separator\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("Default/modlist.txt"), &default_modlist).unwrap();
        crate::profiles::create_profile(&profiles, "A Other", Vec::new(), None).unwrap();
        let other_modlist = format!(
            "{}\r\n# keep other comment\r\n+Group_separator\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("A Other/modlist.txt"), &other_modlist).unwrap();
        crate::profiles::create_profile(&profiles, "Z Blocked", Vec::new(), None).unwrap();
        let blocked_modlist = format!(
            "{}\r\n+Group_separator\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("Z Blocked/modlist.txt"), &blocked_modlist).unwrap();
        let original_entries = core.profile.entries.clone();
        set_read_only(&profiles.join("Z Blocked"), true);

        assert!(rename_separator_impl(&mut core, "Group_separator", "Renamed").is_err());
        set_read_only(&profiles.join("Z Blocked"), false);

        assert!(root.join("data/mods/Group_separator").is_dir());
        assert!(!root.join("data/mods/Renamed_separator").exists());
        assert_eq!(
            std::fs::read_to_string(profiles.join("Default/modlist.txt")).unwrap(),
            default_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("A Other/modlist.txt")).unwrap(),
            other_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("Z Blocked/modlist.txt")).unwrap(),
            blocked_modlist
        );
        assert_eq!(core.profile.entries, original_entries);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remove_separator_rollback_restores_folder_and_profiles_on_failure() {
        let (root, mut core) = fixture("remove-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", Some(0xFF123456));
        std::fs::write(root.join("data/mods/Group_separator/keep.txt"), b"keep").unwrap();
        save_active(
            &mut core,
            &root,
            vec![mod_entry("Mod A", true), sep_entry("Group_separator")],
            BTreeSet::from(["Group".to_string()]),
        );
        crate::profiles::create_profile(&profiles, "A Other", Vec::new(), None).unwrap();
        let other_modlist = format!(
            "{}\r\n# keep other comment\r\n+Group_separator\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("A Other/modlist.txt"), &other_modlist).unwrap();
        let default_modlist = std::fs::read(profiles.join("Default/modlist.txt")).unwrap();
        let default_settings = std::fs::read(profiles.join("Default/settings.ini")).unwrap();
        crate::profiles::create_profile(&profiles, "Z Blocked", Vec::new(), None).unwrap();
        let blocked_modlist = format!(
            "{}\r\n+Group_separator\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("Z Blocked/modlist.txt"), &blocked_modlist).unwrap();
        let original_entries = core.profile.entries.clone();
        let original_collapsed = core.profile.collapsed.clone();
        set_read_only(&profiles.join("Z Blocked"), true);

        assert!(remove_separator_impl(&mut core, "Group_separator").is_err());
        set_read_only(&profiles.join("Z Blocked"), false);

        assert!(root.join("data/mods/Group_separator").is_dir());
        assert_eq!(
            std::fs::read(root.join("data/mods/Group_separator/keep.txt")).unwrap(),
            b"keep"
        );
        assert_eq!(
            crate::library::separator_color(&root.join("data/mods"), "Group_separator"),
            Some(0xFF123456)
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("A Other/modlist.txt")).unwrap(),
            other_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("Z Blocked/modlist.txt")).unwrap(),
            blocked_modlist
        );
        assert_eq!(
            std::fs::read(profiles.join("Default/modlist.txt")).unwrap(),
            default_modlist
        );
        assert_eq!(
            std::fs::read(profiles.join("Default/settings.ini")).unwrap(),
            default_settings
        );
        assert_eq!(core.profile.entries, original_entries);
        assert_eq!(core.profile.collapsed, original_collapsed);
        assert!(!std::fs::read_dir(root.join("data/mods"))
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with(".s2mm-")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remove_separator_rollback_restores_collapsed_settings_on_failure() {
        let (root, mut core) = fixture("remove-collapse-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![mod_entry("Mod A", true)],
            BTreeSet::from(["Group".to_string()]),
        );
        std::fs::write(
            profiles.join("Default/settings.ini"),
            "[Other]\r\nx=1\r\n[UserInterface]\r\ncollapsed_separators=Group\r\nkeep=yes\r\n",
        )
        .unwrap();
        let default_settings = std::fs::read(profiles.join("Default/settings.ini")).unwrap();
        crate::profiles::create_profile(&profiles, "A Other", Vec::new(), None).unwrap();
        std::fs::write(
            profiles.join("A Other/settings.ini"),
            "[UserInterface]\r\ncollapsed_separators=Group\r\nkeep=other\r\n",
        )
        .unwrap();
        let other_settings = std::fs::read(profiles.join("A Other/settings.ini")).unwrap();
        crate::profiles::create_profile(&profiles, "Z Blocked", Vec::new(), None).unwrap();
        std::fs::write(
            profiles.join("Z Blocked/settings.ini"),
            "[UserInterface]\r\ncollapsed_separators=Group\r\n",
        )
        .unwrap();
        let blocked_settings = std::fs::read(profiles.join("Z Blocked/settings.ini")).unwrap();
        let before_collapsed = core.profile.collapsed.clone();
        set_read_only(&profiles.join("Z Blocked"), true);

        assert!(remove_separator_impl(&mut core, "Group_separator").is_err());
        set_read_only(&profiles.join("Z Blocked"), false);

        assert!(root.join("data/mods/Group_separator").is_dir());
        assert_eq!(
            std::fs::read(profiles.join("Default/settings.ini")).unwrap(),
            default_settings
        );
        assert_eq!(
            std::fs::read(profiles.join("A Other/settings.ini")).unwrap(),
            other_settings
        );
        assert_eq!(
            std::fs::read(profiles.join("Z Blocked/settings.ini")).unwrap(),
            blocked_settings
        );
        assert_eq!(core.profile.collapsed, before_collapsed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rollback_error_reports_neutral_context() {
        let error = with_rollback_error(anyhow!("primary"), Err(anyhow!("restore failed")));
        let message = format!("{error:#}");
        assert!(
            message.contains("Restoring the previous state failed"),
            "{message}"
        );
        assert!(!message.contains("separator"), "{message}");
    }

    #[test]
    fn set_collapsed_failure_keeps_in_memory_state_unchanged() {
        let (root, mut core) = fixture("collapsed-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        add_separator_folder(&root, "Group_separator", None);
        save_active(
            &mut core,
            &root,
            vec![mod_entry("Mod A", true), sep_entry("Group_separator")],
            Default::default(),
        );
        let settings_path = profiles.join("Default/settings.ini");
        std::fs::remove_file(&settings_path).unwrap();
        std::fs::create_dir(&settings_path).unwrap();
        let before_collapsed = core.profile.collapsed.clone();

        assert!(set_collapsed_impl(&mut core, &["Group_separator".into()], true).is_err());

        assert_eq!(core.profile.collapsed, before_collapsed);
        let state = core.state_view();
        let collapsed = state.entries.iter().find_map(|entry| match entry {
            ListEntry::Separator {
                id, collapsed, ..
            } if id == "Group_separator" => Some(*collapsed),
            _ => None,
        });
        assert_eq!(collapsed, Some(false));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rescan_failure_restores_database_profiles_and_state() {
        let (root, mut core) = fixture("rescan-rollback");
        let profiles = crate::profiles::profiles_root(&root.join("data"));
        let original_mods = core.db.mods.clone();
        let original_active = core.db.active_profile.clone();
        let original_profile = core.profile.clone();
        let original_warnings = core.recovery_warnings.clone();
        let new_mod = root.join("data/mods/New Mod");
        std::fs::create_dir_all(&new_mod).unwrap();
        std::fs::write(new_mod.join("content.txt"), b"x").unwrap();
        crate::profiles::create_profile(&profiles, "A Other", Vec::new(), None).unwrap();
        let other_modlist = format!(
            "{}\r\n# keep other\r\n+Ghost\r\n+Mod A\r\n",
            storage_format::MODLIST_HEADER
        );
        std::fs::write(profiles.join("A Other/modlist.txt"), &other_modlist).unwrap();
        crate::profiles::create_profile(&profiles, "Z Blocked", Vec::new(), None).unwrap();
        let blocked_modlist = format!("{}\r\n+Mod A\r\n", storage_format::MODLIST_HEADER);
        std::fs::write(profiles.join("Z Blocked/modlist.txt"), &blocked_modlist).unwrap();
        let default_modlist = std::fs::read(profiles.join("Default/modlist.txt")).unwrap();
        set_read_only(&profiles.join("Z Blocked"), true);

        assert!(rescan_state_impl(&mut core).is_err());
        set_read_only(&profiles.join("Z Blocked"), false);

        assert_eq!(
            serde_json::to_value(&core.db.mods).unwrap(),
            serde_json::to_value(&original_mods).unwrap()
        );
        assert_eq!(core.db.active_profile, original_active);
        assert_eq!(core.profile, original_profile);
        assert_eq!(core.recovery_warnings, original_warnings);
        assert_eq!(
            std::fs::read_to_string(profiles.join("A Other/modlist.txt")).unwrap(),
            other_modlist
        );
        assert_eq!(
            std::fs::read_to_string(profiles.join("Z Blocked/modlist.txt")).unwrap(),
            blocked_modlist
        );
        assert_eq!(
            std::fs::read(profiles.join("Default/modlist.txt")).unwrap(),
            default_modlist
        );
        assert!(new_mod.is_dir());
        std::fs::remove_dir_all(root).unwrap();
    }
}
