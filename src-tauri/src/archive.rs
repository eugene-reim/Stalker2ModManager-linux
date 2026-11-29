//! Extracting mod archives (zip / 7z / rar) or copying loose files into staging.

use crate::tr;

use crate::util::{copy_dir, ext_lower};
use anyhow::{bail, Context, Result};
use std::path::Path;

pub const ARCHIVE_EXTS: [&str; 3] = ["zip", "7z", "rar"];
pub const PAK_EXTS: [&str; 4] = ["pak", "utoc", "ucas", "sig"];

pub fn is_supported(path: &Path) -> bool {
    if path.is_dir() {
        return true;
    }
    let ext = ext_lower(&path.to_string_lossy());
    ARCHIVE_EXTS.contains(&ext.as_str())
        || PAK_EXTS.contains(&ext.as_str())
        || matches!(ext.as_str(), "dll" | "asi")
}

/// Puts the content of `src` (archive, folder or loose file) into `dest`.
pub fn unpack(src: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    if src.is_dir() {
        let name = src.file_name().context(tr!("Ungültiger Ordner", "Invalid folder", "Недопустимая папка"))?;
        return copy_dir(src, &dest.join(name));
    }
    let ext = ext_lower(&src.to_string_lossy());
    match ext.as_str() {
        "zip" => {
            let file = std::fs::File::open(src)?;
            let mut zip = zip::ZipArchive::new(file).context(tr!("ZIP-Archiv ist beschädigt", "ZIP archive is damaged", "ZIP-архив повреждён"))?;
            zip.extract(dest).context(tr!("ZIP entpacken", "Extracting ZIP", "Распаковка ZIP"))?;
        }
        "7z" => {
            sevenz_rust2::decompress_file(src, dest).map_err(|e| anyhow::anyhow!(tr!("7z entpacken: {e}", "Extracting 7z: {e}", "Распаковка 7z: {e}", e = e)))?;
        }
        "rar" => {
            let mut archive = unrar::Archive::new(src)
                .open_for_processing()
                .map_err(|e| anyhow::anyhow!(tr!("RAR öffnen: {e}", "Opening RAR: {e}", "Открытие RAR: {e}", e = e)))?;
            while let Some(header) = archive.read_header().map_err(|e| anyhow::anyhow!(tr!("RAR lesen: {e}", "Reading RAR: {e}", "Чтение RAR: {e}", e = e)))? {
                archive = if header.entry().is_file() {
                    header
                        .extract_with_base(dest)
                        .map_err(|e| anyhow::anyhow!(tr!("RAR entpacken: {e}", "Extracting RAR: {e}", "Распаковка RAR: {e}", e = e)))?
                } else {
                    header.skip().map_err(|e| anyhow::anyhow!(tr!("RAR lesen: {e}", "Reading RAR: {e}", "Чтение RAR: {e}", e = e)))?
                };
            }
        }
        e if PAK_EXTS.contains(&e) => {
            // A loose pak: bring its IoStore siblings (same stem) along.
            let stem = src.file_stem().context(tr!("Ungültiger Dateiname", "Invalid file name", "Недопустимое имя файла"))?.to_string_lossy().to_lowercase();
            let dir = src.parent().context(tr!("Ungültiger Pfad", "Invalid path", "Недопустимый путь"))?;
            for entry in std::fs::read_dir(dir)?.flatten() {
                let p = entry.path();
                let pe = ext_lower(&p.to_string_lossy());
                let ps = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                if p.is_file() && ps == stem && PAK_EXTS.contains(&pe.as_str()) {
                    std::fs::copy(&p, dest.join(entry.file_name()))?;
                }
            }
        }
        "dll" | "asi" => {
            std::fs::copy(src, dest.join(src.file_name().unwrap()))?;
        }
        _ => bail!(tr!("Nicht unterstütztes Dateiformat: .{ext}", "Unsupported file format: .{ext}", "Неподдерживаемый формат файла: .{ext}", ext = ext)),
    }
    normalize_entry_names(dest)?;
    Ok(())
}

/// Windows tools sometimes store `\` in archive entry names. On Unix that
/// becomes part of the file name, so `fomod\ModuleConfig.xml` is one file
/// instead of a folder. Rename such entries into real nested paths.
fn normalize_entry_names(dest: &Path) -> Result<()> {
    let mut paths: Vec<std::path::PathBuf> = walkdir::WalkDir::new(dest)
        .min_depth(1)
        .into_iter()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains('\\'))
        .map(|e| e.into_path())
        .collect();
    // Deepest first: children are renamed inside their parent, then the parent
    // can be moved without invalidating the remaining work list.
    paths.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for path in paths {
        if !path.exists() {
            continue;
        }
        let Some(name) = path.file_name() else { continue };
        let parts: Vec<String> = name
            .to_string_lossy()
            .split('\\')
            .filter(|part| !part.is_empty() && *part != "." && *part != "..")
            .map(str::to_string)
            .collect();
        if parts.is_empty() {
            continue;
        }
        let Some(parent) = path.parent() else { continue };
        let mut target_parent = parent.to_path_buf();
        for part in &parts[..parts.len() - 1] {
            target_parent.push(part);
        }
        std::fs::create_dir_all(&target_parent)?;
        let target = target_parent.join(&parts[parts.len() - 1]);
        if target == path {
            continue;
        }
        if target.exists() {
            if path.is_dir() && target.is_dir() {
                merge_dir(&path, &target)?;
            }
            if path.exists() {
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
        } else {
            std::fs::rename(&path, &target).with_context(|| tr!("Archivpfad umbenennen", "Renaming archive path", "Переименование пути архива"))?;
        }
    }
    Ok(())
}

/// Moves the contents of `from` into `to`, which already exists.
fn merge_dir(from: &Path, to: &Path) -> Result<()> {
    for entry in std::fs::read_dir(from)?.flatten() {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if target.exists() {
            if source.is_dir() && target.is_dir() {
                merge_dir(&source, &target)?;
            }
            continue;
        }
        std::fs::rename(&source, &target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn normalizes_windows_separators_and_detects_fomod() {
        let root = std::env::temp_dir().join(format!("s2mm-backslash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join("backslash.zip");
        let fomod = r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <moduleName>Backslash FOMOD</moduleName>
  <requiredInstallFiles>
    <folder source="common\Stalker2" destination="Stalker2" />
  </requiredInstallFiles>
  <installSteps>
    <installStep name="Variant">
      <optionalFileGroups>
        <group name="Build" type="SelectExactlyOne">
          <plugins>
            <plugin name="Standard">
              <image path="images\preview.png" />
              <files><folder source="builds\Standard\Stalker2" destination="Stalker2" /></files>
              <typeDescriptor><type name="Optional" /></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;
        write_zip(
            &archive,
            &[
                ("fomod\\ModuleConfig.xml", fomod.as_bytes()),
                ("fomod\\info.xml", b"<fomod><Name>Backslash FOMOD</Name></fomod>"),
                ("fomod\\images\\preview.png", b"png"),
                ("builds\\Standard\\Stalker2\\Content\\Paks\\~mods\\x.pak", b"pak"),
                ("common\\Stalker2\\Binaries\\Win64\\ue4ss\\Mods\\M\\enabled.txt", b""),
            ],
        );

        let files = root.join("files");
        unpack(&archive, &files).unwrap();
        assert!(files.join("fomod/ModuleConfig.xml").is_file());
        assert!(!files.join("fomod\\ModuleConfig.xml").exists());
        assert!(files.join("builds/Standard/Stalker2/Content/Paks/~mods/x.pak").is_file());
        assert!(files.join("common/Stalker2/Binaries/Win64/ue4ss/Mods/M/enabled.txt").is_file());

        let analysis = crate::layout::analyze(&files);
        assert!(analysis.layout.fomod);
        assert_eq!(analysis.layout.groups.len(), 1);
        assert_eq!(analysis.layout.groups[0].options[0].files[0].src, "builds/Standard/Stalker2");
        // Images live inside `fomod/` and are returned relative to the content root.
        assert_eq!(analysis.layout.groups[0].options[0].image.as_deref(), Some("fomod/images/preview.png"));
        assert!(files.join("fomod/images/preview.png").is_file());
        assert_eq!(analysis.layout.base[0].src, "common/Stalker2");
        std::fs::remove_dir_all(root).unwrap();
    }
}
