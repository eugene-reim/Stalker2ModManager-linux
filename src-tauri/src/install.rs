//! Staging a mod: unpack it into a mod folder, analyse it and produce a ModEntry.

use crate::archive;
use crate::layout::{analyze, Analysis};
use crate::library;
use crate::storage_format;
use crate::model::{ModEntry, NexusRef};
use crate::tr;
use crate::util::resolve_ci;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default, Clone)]
pub struct InstallMeta {
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub summary: Option<String>,
    pub picture_url: Option<String>,
    pub nexus: Option<NexusRef>,
}

/// Parses Nexus download names like `Better Weapons-664-1-2-1732400000`.
pub fn parse_nexus_filename(stem: &str) -> Option<(String, u64, Option<String>)> {
    let parts: Vec<&str> = stem.split('-').collect();
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let t = parts.iter().rposition(|p| digits(p) && p.len() >= 9)?;
    if t < 2 {
        return None;
    }
    let (i, id) = (1..t)
        .filter(|&i| digits(parts[i]))
        .filter_map(|i| parts[i].parse::<u64>().ok().map(|v| (i, v)))
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?;
    let name = parts[..i].join("-").trim().to_string();
    if name.is_empty() {
        return None;
    }
    let version = (i + 1 < t).then(|| parts[i + 1..t].join("."));
    Some((name, id, version))
}

fn ensure_ue4ss_enabled(files: &Path) {
    for e in walkdir::WalkDir::new(files).into_iter().flatten() {
        if e.file_type().is_file()
            && e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("main.lua")
        {
            let scripts = e.path().parent();
            if scripts
                .and_then(|s| s.file_name())
                .map(|n| n.to_string_lossy().eq_ignore_ascii_case("scripts"))
                != Some(true)
            {
                continue;
            }
            if let Some(mod_dir) = scripts.and_then(|s| s.parent()) {
                // Mods next to a mods.txt (e.g. UE4SS's bundled ones) are controlled by that list.
                let listed = mod_dir
                    .parent()
                    .map(|p| resolve_ci(p, "mods.txt").is_some())
                    .unwrap_or(false);
                if !listed && resolve_ci(mod_dir, "enabled.txt").is_none() {
                    let _ = std::fs::write(mod_dir.join("enabled.txt"), b"");
                }
            }
        }
    }
}

/// Unpacks `src` into `<mods_root>/<folder>` and builds the entry. When
/// `existing` is given the mod is replaced in place (update) and its option
/// choices are carried over.
#[allow(dead_code)]
pub fn stage(
    mods_root: &Path,
    src: &Path,
    meta: InstallMeta,
    existing: Option<&ModEntry>,
) -> Result<ModEntry> {
    Ok(stage_with_report(mods_root, src, meta, existing, None)?.0)
}

/// Same as [`stage`] but reports metadata recovery warnings and can back up an
/// invalid existing root `meta.ini` into `backup_dir`.
pub fn stage_with_report(
    mods_root: &Path,
    src: &Path,
    meta: InstallMeta,
    existing: Option<&ModEntry>,
    backup_dir: Option<&Path>,
) -> Result<(ModEntry, Vec<String>)> {
    if !src.exists() {
        bail!(tr!("{} does not exist", "{} не существует", src.display()));
    }
    if !archive::is_supported(src) {
        bail!(tr!(
            "{}: unsupported format (allowed: zip, 7z, rar, pak/utoc/ucas, dll/asi, folders)",
            "{}: неподдерживаемый формат (допустимы: zip, 7z, rar, pak/utoc/ucas, dll/asi, папки)",
            src.display()
        ));
    }
    std::fs::create_dir_all(mods_root)?;
    let taken = library::existing_folder_names(mods_root);
    let tmp = mods_root.join(format!(".s2mm-tmp-{}", uuid::Uuid::new_v4().simple()));
    let mut warnings = Vec::new();
    let result: Result<ModEntry> = (|| {
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        archive::unpack(src, &tmp)?;
        if walkdir::WalkDir::new(&tmp)
            .into_iter()
            .flatten()
            .all(|entry| !entry.file_type().is_file())
        {
            bail!(tr!(
                "{} contains no files",
                "{} не содержит файлов",
                src.display()
            ));
        }
        ensure_ue4ss_enabled(&tmp);
        let Analysis {
            layout,
            name,
            author,
            version,
        } = analyze(&tmp);
        let file_name = src.file_name().map(|s| s.to_string_lossy().into_owned());
        let stem = if src.is_dir() {
            file_name.clone().unwrap_or_default()
        } else {
            src.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let parsed = parse_nexus_filename(&stem);
        let nexus = meta
            .nexus
            .clone()
            .or_else(|| existing.and_then(|e| e.nexus.clone()))
            .or_else(|| {
                parsed.as_ref().map(|(_, id, _)| NexusRef {
                    game_domain: crate::game::NEXUS_DOMAIN.into(),
                    mod_id: *id,
                    file_id: None,
                })
            });
        let display_name = existing
            .map(|e| e.name.clone())
            .or(meta.name.clone())
            .or(name)
            .or(parsed.as_ref().map(|p| p.0.clone()))
            .unwrap_or_else(|| stem.replace(['_', '.'], " ").trim().to_string());
        let folder_name = match existing {
            Some(old) => old.id.clone(),
            None => {
                let base = library::safe_mod_folder_name(&display_name);
                storage_format::unique_folder_name(&base, &taken)
            }
        };
        if let Some(old) = existing {
            let old_meta = mods_root.join(&old.id).join("meta.ini");
            if old_meta.is_file() {
                std::fs::copy(&old_meta, tmp.join("meta.ini"))?;
            }
        }
        // Carry option choices over by group/option name.
        let mut selection = BTreeMap::new();
        let mut mapped_all = true;
        if let Some(old) = existing {
            for g in &layout.groups {
                let old_group = old
                    .layout
                    .groups
                    .iter()
                    .find(|og| og.name == g.name && og.step == g.step);
                match old_group.and_then(|og| old.selection.get(&og.id).map(|s| (og, s))) {
                    Some((og, chosen)) => {
                        let names: Vec<&String> = og
                            .options
                            .iter()
                            .filter(|o| chosen.contains(&o.id))
                            .map(|o| &o.name)
                            .collect();
                        let ids: Vec<String> = g
                            .options
                            .iter()
                            .filter(|o| names.contains(&&o.name))
                            .map(|o| o.id.clone())
                            .collect();
                        if ids.len() != names.len() {
                            mapped_all = false;
                        }
                        selection.insert(g.id.clone(), ids);
                    }
                    None => mapped_all = false,
                }
            }
        }
        let needs_setup = !layout.groups.is_empty() && (existing.is_none() || !mapped_all);
        let t = crate::util::now();
        let entry = ModEntry {
            id: folder_name.clone(),
            name: folder_name.clone(),
            version: meta
                .version
                .or(version)
                .or(parsed.and_then(|p| p.2))
                .or(existing.and_then(|e| e.version.clone())),
            author: meta
                .author
                .or(author)
                .or(existing.and_then(|e| e.author.clone())),
            summary: meta.summary.or(existing.and_then(|e| e.summary.clone())),
            category: existing.and_then(|e| e.category.clone()),
            notes: existing.map(|e| e.notes.clone()).unwrap_or_default(),
            installed_at: existing.map(|e| e.installed_at).unwrap_or(t),
            updated_at: t,
            archive_name: file_name,
            nexus,
            picture_url: meta
                .picture_url
                .or(existing.and_then(|e| e.picture_url.clone())),
            layout,
            root_layout: false,
            selection,
            excluded_files: existing
                .map(|e| e.excluded_files.clone())
                .unwrap_or_default(),
            dll_targets: existing.map(|e| e.dll_targets.clone()).unwrap_or_default(),
            forced_files: existing.map(|e| e.forced_files.clone()).unwrap_or_default(),
            forced_dirs: existing.map(|e| e.forced_dirs.clone()).unwrap_or_default(),
            generated_from: existing.and_then(|e| e.generated_from.clone()),
            fixed_targets: existing
                .map(|e| e.fixed_targets.clone())
                .unwrap_or_default(),
            needs_setup,
            update: None,
        };
        if let Some(warning) =
            library::write_meta_with_backup(&tmp.join("meta.ini"), &entry, backup_dir)?
        {
            warnings.push(warning);
        }
        let final_dir = mods_root.join(&folder_name);
        if final_dir.exists() {
            let old = mods_root.join(format!(".s2mm-old-{}", uuid::Uuid::new_v4().simple()));
            crate::util::move_path(&final_dir, &old).with_context(|| {
                tr!(
                    "Moving the old mod version (files in use?)",
                    "Перемещение старой версии мода (файлы используются?)"
                )
            })?;
            if let Err(error) = crate::util::move_path(&tmp, &final_dir) {
                let _ = crate::util::move_path(&old, &final_dir);
                return Err(error.into());
            }
            let _ = std::fs::remove_dir_all(&old);
        } else if let Err(error) = crate::util::move_path(&tmp, &final_dir) {
            return Err(error.into());
        }
        Ok(entry)
    })();
    match result {
        Ok(entry) => Ok((entry, warnings)),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&tmp);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_over_read_only_files() {
        let root = std::env::temp_dir().join(format!("s2mm-ro-{}", uuid::Uuid::new_v4().simple()));
        let src = root.join("src/MyMod");
        std::fs::create_dir_all(src.join("Mods/MyMod/Scripts")).unwrap();
        let file = src.join("Mods/MyMod/Scripts/main.lua");
        std::fs::write(&file, "print(1)").unwrap();
        crate::tweaks::set_readonly(&file, true).unwrap();
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let first = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert_eq!(first.id, "MyMod");
        assert_eq!(first.name, "MyMod");
        let installed = mods
            .join(&first.id)
            .join("MyMod/Mods/MyMod/Scripts/main.lua");
        assert!(installed.is_file(), "{}", installed.display());
        assert!(!mods.join("MyMod/files").exists());
        assert!(mods.join("MyMod/meta.ini").is_file());
        crate::tweaks::set_readonly(&installed, true).unwrap();
        let second = stage(&mods, &src, InstallMeta::default(), Some(&first)).unwrap();
        assert_eq!(first.id, second.id);
        let reinstalled = mods
            .join(&second.id)
            .join("MyMod/Mods/MyMod/Scripts/main.lua");
        assert!(reinstalled.is_file(), "{}", reinstalled.display());
        assert!(mods.join("MyMod/meta.ini").is_file());
        let _ = std::fs::remove_dir_all(&root);
        assert!(!root.exists());
    }

    #[test]
    fn stage_uses_unique_sanitized_folder_and_content_root() {
        let root =
            std::env::temp_dir().join(format!("s2mm-stage-name-{}", uuid::Uuid::new_v4().simple()));
        let src = root.join("src/Mod_P.pak");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, b"fake").unwrap();
        let mods = root.join("mods");
        std::fs::create_dir_all(mods.join("Mod Name")).unwrap();
        let meta = InstallMeta {
            name: Some("Mod: Name".into()),
            ..Default::default()
        };
        let first = stage(&mods, &src, meta.clone(), None).unwrap();
        assert_eq!(first.id, "Mod Name (2)");
        assert_eq!(first.name, first.id);
        let second = stage(&mods, &src, meta, None).unwrap();
        assert_eq!(second.id, "Mod Name (3)");
        assert!(mods.join("Mod Name (2)/meta.ini").is_file());
        assert!(!mods.join("Mod Name (2)/files").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stage_backs_up_invalid_root_meta_from_archive() {
        let root =
            std::env::temp_dir().join(format!("s2mm-stage-meta-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("ModWithMeta.zip");
        {
            use std::io::Write;
            let file = std::fs::File::create(&src).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("Mod_P.pak", opts).unwrap();
            zip.write_all(b"pak").unwrap();
            zip.start_file("meta.ini", opts).unwrap();
            zip.write_all(b"\0bad").unwrap();
            zip.finish().unwrap();
        }
        let mods = root.join("mods");
        let backups = root.join("backups");
        let (entry, warnings) =
            stage_with_report(&mods, &src, InstallMeta::default(), None, Some(&backups)).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
        let meta = std::fs::read_to_string(mods.join(&entry.id).join("meta.ini")).unwrap();
        assert!(meta.contains("[General]"), "{meta}");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn nexus_names() {
        assert_eq!(
            parse_nexus_filename("Better Weapons-664-1-2-1732400000"),
            Some(("Better Weapons".into(), 664, Some("1.2".into())))
        );
        assert_eq!(
            parse_nexus_filename("Stalker-2-Fix-123-1-0-1732400000"),
            Some(("Stalker-2-Fix".into(), 123, Some("1.0".into())))
        );
        assert_eq!(parse_nexus_filename("MyMod_P"), None);
    }
}
