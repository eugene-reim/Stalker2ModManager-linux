//! Staging a mod: unpack it into a mod folder, analyse it and produce a ModEntry.

use crate::archive;
use crate::install_layout::{classify, InstallRoute, RejectReason};
use crate::layout::{analyze, Analysis};
use crate::library;
use crate::model::{ModEntry, ModLayout, NexusRef};
use crate::storage_format;
use crate::tr;
use crate::util::{join_rel, rel_path, resolve_ci};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveRejected {
    pub reason: RejectReason,
}

impl std::fmt::Display for ArchiveRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&reject_message(self.reason))
    }
}

impl std::error::Error for ArchiveRejected {}

pub fn reason(err: &anyhow::Error) -> Option<RejectReason> {
    err.downcast_ref::<ArchiveRejected>()
        .map(|error| error.reason)
}

pub fn reject_message(reason: RejectReason) -> String {
    match reason {
        RejectReason::RootBinary => tr!(
            "Nothing was installed: the archive has DLL, ASI or config files at its root or in a top-level mod folder, so no files were copied into the game folder and the archive was not modified.",
            "Ничего не установлено: в корне архива или в папке мода верхнего уровня есть DLL-, ASI- или конфигурационные файлы, поэтому файлы не скопированы в папку игры, а архив не изменён."
        ),
        RejectReason::RootScript => tr!(
            "Nothing was installed: the archive has Scripts/main.lua at its root or in a top-level mod folder, so no files were copied into the game folder and the archive was not modified.",
            "Ничего не установлено: в корне архива или в папке мода верхнего уровня есть Scripts/main.lua, поэтому файлы не скопированы в папку игры, а архив не изменён."
        ),
        RejectReason::Fomod => tr!(
            "Nothing was installed: the archive is a FOMOD installer, so no files were copied into the game folder and the archive was not modified.",
            "Ничего не установлено: архив является установщиком FOMOD, поэтому файлы не скопированы в папку игры, а архив не изменён."
        ),
        RejectReason::MixedRoots => tr!(
            "Nothing was installed: the archive mixes Stalker 2 root folders in an ambiguous layout, so no files were copied into the game folder and the archive was not modified.",
            "Ничего не установлено: архив смешивает корневые папки Stalker 2 в неоднозначной структуре, поэтому файлы не скопированы в папку игры, а архив не изменён."
        ),
        RejectReason::UnknownPackaging => tr!(
            "Nothing was installed: the archive has no recognizable mod structure, so no files were copied into the game folder and the archive was not modified.",
            "Ничего не установлено: в архиве нет распознаваемой структуры мода, поэтому файлы не скопированы в папку игры, а архив не изменён."
        ),
    }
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

#[cfg(test)]
pub(crate) fn ensure_ue4ss_enabled_for_test(files: &Path) {
    ensure_ue4ss_enabled(files);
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
        let extracted = tmp.join("extracted");
        archive::unpack(src, &extracted)?;
        let extracted_files: Vec<String> = walkdir::WalkDir::new(&extracted)
            .into_iter()
            .flatten()
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| rel_path(&extracted, entry.path()))
            .collect();
        if extracted_files.is_empty() {
            bail!(tr!(
                "{} contains no files",
                "{} не содержит файлов",
                src.display()
            ));
        }
        let routed = match classify(&extracted_files) {
            InstallRoute::Rooted(routed) => routed,
            InstallRoute::Rejected(reason) => {
                return Err(ArchiveRejected { reason }.into());
            }
        };
        let payload = tmp.join("payload");
        std::fs::create_dir_all(&payload)?;
        for file in &routed {
            let source = join_rel(&extracted, &file.src);
            let destination = join_rel(&payload, &file.dest);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &destination).with_context(|| {
                tr!(
                    "Copying {file} from the archive",
                    "Копирование {file} из архива",
                    file = file.src
                )
            })?;
        }
        if let Some(archive_meta) = resolve_ci(&extracted, "meta.ini") {
            if archive_meta.is_file() {
                std::fs::copy(&archive_meta, payload.join("meta.ini"))?;
            }
        }
        ensure_ue4ss_enabled(&payload);
        let Analysis {
            name,
            author,
            version,
            ..
        } = analyze(&extracted);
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
                std::fs::copy(&old_meta, payload.join("meta.ini"))?;
            }
        }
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
            layout: ModLayout::default(),
            root_layout: true,
            selection: BTreeMap::new(),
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
            needs_setup: false,
            update: None,
        };
        if let Some(warning) =
            library::write_meta_with_backup(&payload.join("meta.ini"), &entry, backup_dir)?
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
            if let Err(error) = crate::util::move_path(&payload, &final_dir) {
                let _ = crate::util::move_path(&old, &final_dir);
                return Err(error.into());
            }
            let _ = std::fs::remove_dir_all(&old);
        } else if let Err(error) = crate::util::move_path(&payload, &final_dir) {
            return Err(error.into());
        }
        let _ = std::fs::remove_dir_all(&tmp);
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
    use crate::install_layout::RejectReason;

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        use std::io::Write;
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    fn temp_root(label: &str) -> std::path::PathBuf {
        let root =
            std::env::temp_dir().join(format!("s2mm-{label}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn update_over_read_only_files() {
        let root = std::env::temp_dir().join(format!("s2mm-ro-{}", uuid::Uuid::new_v4().simple()));
        let src = root.join("src/MyMod");
        std::fs::create_dir_all(&src).unwrap();
        let file = src.join("weight.pak");
        std::fs::write(&file, b"pak").unwrap();
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let first = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert_eq!(first.id, "MyMod");
        assert_eq!(first.name, "MyMod");
        let installed = mods.join(&first.id).join("~mods/MyMod/weight.pak");
        assert!(installed.is_file(), "{}", installed.display());
        assert!(!mods.join("MyMod/files").exists());
        assert!(mods.join("MyMod/meta.ini").is_file());
        crate::tweaks::set_readonly(&installed, true).unwrap();
        let second = stage(&mods, &src, InstallMeta::default(), Some(&first)).unwrap();
        assert_eq!(first.id, second.id);
        let reinstalled = mods.join(&second.id).join("~mods/MyMod/weight.pak");
        assert!(reinstalled.is_file(), "{}", reinstalled.display());
        assert!(mods.join("MyMod/meta.ini").is_file());
        let _ = std::fs::remove_dir_all(&root);
        assert!(!root.exists());
    }

    #[test]
    fn wrapper_with_companions_stages_rooted_mod() {
        let root = temp_root("rooted-wrapper");
        let src = root.join("Improving Stashes Loot.zip");
        make_zip(
            &src,
            &[
                ("Improving Stashes Loot/isl.pak", b"pak"),
                ("Improving Stashes Loot/isl.exe", b"exe"),
                ("Improving Stashes Loot/readme.txt", b"readme"),
            ],
        );
        let mods = root.join("mods");
        let entry = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert!(entry.root_layout);
        assert!(entry.layout.root.is_empty());
        assert!(!entry.layout.fomod);
        assert!(entry.layout.base.is_empty());
        assert!(entry.layout.groups.is_empty());
        assert!(entry.layout.conditionals.is_empty());
        assert!(entry.selection.is_empty());
        assert!(!entry.needs_setup);
        let dir = mods.join(&entry.id);
        for rel in [
            "~mods/Improving Stashes Loot/isl.pak",
            "~mods/Improving Stashes Loot/isl.exe",
            "~mods/Improving Stashes Loot/readme.txt",
            "meta.ini",
        ] {
            assert!(
                dir.join(rel).is_file(),
                "{rel} missing in {}",
                dir.display()
            );
        }
        assert!(!dir.join("files").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn explicit_stalker2_archive_stores_all_root_folders() {
        let root = temp_root("rooted-stalker2");
        let src = root.join("ExplicitTree.zip");
        make_zip(
            &src,
            &[
                ("Stalker2/Content/Paks/~mods/X/a.pak", b"pak"),
                ("Stalker2/Binaries/Win64/winmm.dll", b"dll"),
                ("Stalker2/Engine.ini", b"cfg"),
            ],
        );
        let mods = root.join("mods");
        let entry = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert!(entry.root_layout);
        assert!(entry.layout.groups.is_empty());
        let dir = mods.join(&entry.id);
        for rel in [
            "~mods/X/a.pak",
            "Win64/winmm.dll",
            "GameRoot/Stalker2/Engine.ini",
            "meta.ini",
        ] {
            assert!(
                dir.join(rel).is_file(),
                "{rel} missing in {}",
                dir.display()
            );
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejected_archive_returns_typed_error_without_temp_or_final_folder() {
        let root = temp_root("rejected-cleanup");
        let src = root.join("Fomod.zip");
        make_zip(
            &src,
            &[("fomod/ModuleConfig.xml", b"<config/>"), ("a.pak", b"pak")],
        );
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let err = stage_with_report(&mods, &src, InstallMeta::default(), None, None).unwrap_err();
        let rejected = err
            .downcast_ref::<ArchiveRejected>()
            .expect("expected ArchiveRejected");
        assert_eq!(rejected.reason, RejectReason::Fomod);
        assert_eq!(reason(&err), Some(RejectReason::Fomod));
        let leftovers: Vec<_> = std::fs::read_dir(&mods)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(leftovers.is_empty(), "unexpected leftovers: {leftovers:?}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejected_reinstall_preserves_existing_mod() {
        let root = temp_root("rejected-reinstall");
        let good = root.join("Good.zip");
        make_zip(
            &good,
            &[("Wrapper/a.pak", b"good"), ("Wrapper/readme.txt", b"old")],
        );
        let bad = root.join("Bad.zip");
        make_zip(&bad, &[("plugin.dll", b"bad")]);
        let mods = root.join("mods");
        let entry = stage(&mods, &good, InstallMeta::default(), None).unwrap();
        let dir = mods.join(&entry.id);
        let installed = dir.join("~mods/Wrapper/a.pak");
        let meta_path = dir.join("meta.ini");
        let meta_before = std::fs::read(&meta_path).unwrap();
        let err = stage(&mods, &bad, InstallMeta::default(), Some(&entry)).unwrap_err();
        assert_eq!(reason(&err), Some(RejectReason::RootBinary));
        assert_eq!(std::fs::read(&installed).unwrap(), b"good");
        assert_eq!(std::fs::read(&meta_path).unwrap(), meta_before);
        let names: Vec<_> = std::fs::read_dir(&mods)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![entry.id.clone()],
            "unexpected entries: {names:?}"
        );
        assert!(names.iter().all(|name| !name.starts_with(".s2mm-")));
        std::fs::remove_dir_all(&root).unwrap();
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
    fn loose_dll_is_rejected_without_mod_folder_or_temp() {
        let root = temp_root("loose-dll");
        let src = root.join("plugin.dll");
        std::fs::write(&src, b"dll").unwrap();
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let err = stage_with_report(&mods, &src, InstallMeta::default(), None, None).unwrap_err();
        let rejected = err
            .downcast_ref::<ArchiveRejected>()
            .expect("expected ArchiveRejected");
        assert_eq!(rejected.reason, RejectReason::RootBinary);
        assert_eq!(reason(&err), Some(RejectReason::RootBinary));
        let leftovers: Vec<_> = std::fs::read_dir(&mods)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(leftovers.is_empty(), "unexpected leftovers: {leftovers:?}");
        assert_eq!(std::fs::read(&src).unwrap(), b"dll");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn loose_pak_stages_flat_mod_with_root_layout_and_plan_mapping() {
        let root = temp_root("loose-pak");
        let src = root.join("loose.pak");
        std::fs::write(&src, b"pak-data").unwrap();
        let mods = root.join("mods");
        let entry = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert!(entry.root_layout);
        assert!(!entry.needs_setup);
        let dir = mods.join(&entry.id);
        let installed = dir.join("~mods/loose.pak");
        assert!(installed.is_file(), "{}", installed.display());
        assert_eq!(std::fs::read(&installed).unwrap(), b"pak-data");
        assert!(!dir.join("files").exists());
        assert!(dir.join("meta.ini").is_file());
        let logical: Vec<String> = crate::plan::resolve_mod_files(&dir, &entry, false)
            .into_iter()
            .map(|file| file.logical)
            .collect();
        assert!(
            logical
                .iter()
                .any(|item| item == "Stalker2/Content/Paks/~mods/loose.pak"),
            "{logical:?}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn folder_input_stages_wrapper_under_mods() {
        let root = temp_root("folder-wrapper");
        let src = root.join("PackFolder");
        let inner = src.join("Wrapper");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("mod.pak"), b"pak").unwrap();
        std::fs::write(inner.join("readme.txt"), b"readme").unwrap();
        let mods = root.join("mods");
        let entry = stage(&mods, &src, InstallMeta::default(), None).unwrap();
        assert!(entry.root_layout);
        assert!(!entry.needs_setup);
        let dir = mods.join(&entry.id);
        let pak = dir.join("~mods/PackFolder/Wrapper/mod.pak");
        assert!(pak.is_file(), "{}", pak.display());
        assert_eq!(std::fs::read(&pak).unwrap(), b"pak");
        assert!(dir.join("~mods/PackFolder/Wrapper/readme.txt").is_file());
        assert!(!dir.join("files").exists());
        let logical: Vec<String> = crate::plan::resolve_mod_files(&dir, &entry, false)
            .into_iter()
            .map(|file| file.logical)
            .collect();
        assert!(
            logical
                .iter()
                .any(|item| item == "Stalker2/Content/Paks/~mods/PackFolder/Wrapper/mod.pak"),
            "{logical:?}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejected_folder_with_root_dll_leaves_no_mod_or_temp() {
        let root = temp_root("folder-dll");
        let src = root.join("BadFolder");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("plugin.dll"), b"dll").unwrap();
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let err = stage_with_report(&mods, &src, InstallMeta::default(), None, None).unwrap_err();
        let rejected = err
            .downcast_ref::<ArchiveRejected>()
            .expect("expected ArchiveRejected");
        assert_eq!(rejected.reason, RejectReason::RootBinary);
        assert_eq!(reason(&err), Some(RejectReason::RootBinary));
        let leftovers: Vec<_> = std::fs::read_dir(&mods)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(leftovers.is_empty(), "unexpected leftovers: {leftovers:?}");
        assert_eq!(std::fs::read(src.join("plugin.dll")).unwrap(), b"dll");
        std::fs::remove_dir_all(&root).unwrap();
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
