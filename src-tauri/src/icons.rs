//! Executable icon extraction for the launch target selector.
//!
//! Only configured launch targets from core state are read. Extraction is
//! best-effort: missing files, non-PE files and unsupported extensions simply
//! produce no icon.

use crate::Core;
use base64::Engine as _;
use icoextract_rs::thumbnail::{generate_thumbnail, ThumbnailOptions};
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const ICON_SIZE: u32 = 64;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Upper bound for cached PNG files; older entries are pruned best-effort.
const MAX_CACHE_FILES: usize = 128;

/// Configured launch targets captured from core state.
#[derive(Clone, Debug, Default)]
pub(crate) struct IconTargets {
    pub(crate) data_dir: PathBuf,
    pub(crate) game_exe: Option<String>,
    pub(crate) game_root: Option<String>,
    pub(crate) tools: Vec<(String, String)>,
}

impl IconTargets {
    pub(crate) fn from_core(core: &Core) -> Self {
        IconTargets {
            data_dir: core.paths.data.clone(),
            game_exe: core
                .db
                .settings
                .game_profile
                .as_ref()
                .map(|p| p.exe.clone()),
            game_root: core
                .db
                .settings
                .game_profile
                .as_ref()
                .map(|p| p.root.clone()),
            tools: core
                .db
                .tools
                .iter()
                .map(|tool| (tool.id.clone(), tool.path.clone()))
                .collect(),
        }
    }

    pub(crate) fn collect(&self) -> BTreeMap<String, String> {
        let game_root = self.game_root.as_deref();
        let mut icons = BTreeMap::new();
        if let Some(exe) = self.game_exe.as_deref() {
            if let Some(icon) = icon_for_target(&self.data_dir, exe, game_root) {
                icons.insert("game".to_string(), icon);
            }
        }
        for (id, path) in &self.tools {
            if id.is_empty() || id == "game" {
                continue;
            }
            if let Some(icon) = icon_for_target(&self.data_dir, path, game_root) {
                icons.insert(id.clone(), icon);
            }
        }
        icons
    }
}

fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("icons")
}

fn resolve_exe(raw: &str, game_root: Option<&str>) -> Option<(PathBuf, Metadata)> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut path = crate::tools::expand_path(raw);
    if path.is_relative() {
        let root = game_root?.trim();
        if root.is_empty() {
            return None;
        }
        path = Path::new(root).join(path);
    }
    if !path.is_absolute() || crate::tools::extension(&path) != "exe" {
        return None;
    }
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some((path, meta))
}

fn icon_for_target(data_dir: &Path, raw: &str, game_root: Option<&str>) -> Option<String> {
    let (path, meta) = resolve_exe(raw, game_root)?;
    let cached_path = cache_file(data_dir, &path, &meta);
    let bytes = match read_cached_png(&cached_path) {
        Some(bytes) => bytes,
        None => extract_icon(data_dir, &cached_path, &path)?,
    };
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn read_cached_png(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    bytes.starts_with(PNG_MAGIC).then_some(bytes)
}

fn extract_icon(data_dir: &Path, cached_path: &Path, exe: &Path) -> Option<Vec<u8>> {
    let dir = cache_dir(data_dir);
    let can_cache = std::fs::create_dir_all(&dir).is_ok();
    let work_dir = if can_cache {
        dir.clone()
    } else {
        std::env::temp_dir()
    };
    let name = cached_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "icon.png".into());
    let temp = work_dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let extracted = generate_thumbnail(exe, &temp, ThumbnailOptions::new(ICON_SIZE, true))
        .ok()
        .and_then(|_| std::fs::read(&temp).ok())
        .filter(|bytes| bytes.starts_with(PNG_MAGIC));
    if extracted.is_some() && can_cache {
        if std::fs::rename(&temp, cached_path).is_ok() {
            prune_cache(&dir);
        } else {
            let _ = std::fs::remove_file(&temp);
        }
    } else {
        let _ = std::fs::remove_file(&temp);
    }
    extracted
}

fn prune_cache(dir: &Path) {
    let entries = cache_entries(dir);
    let Some(remove_count) = entries.len().checked_sub(MAX_CACHE_FILES) else {
        return;
    };
    for (_, path) in entries.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

fn cache_entries(dir: &Path) -> Vec<(SystemTime, PathBuf)> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(SystemTime, PathBuf)> = read_dir
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .map(|path| {
            let modified = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .unwrap_or(UNIX_EPOCH);
            (modified, path)
        })
        .collect();
    entries.sort_by_key(|(modified, _)| *modified);
    entries
}

fn fnv1a128(hash: &mut u128, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u128::from(*byte);
        *hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
}

fn cache_file(data_dir: &Path, path: &Path, meta: &Metadata) -> PathBuf {
    let mut hash = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58du128;
    let path_bytes = path.to_string_lossy();
    fnv1a128(&mut hash, &(path_bytes.len() as u64).to_le_bytes());
    fnv1a128(&mut hash, path_bytes.as_bytes());
    fnv1a128(&mut hash, &meta.len().to_le_bytes());
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| (duration.as_secs(), duration.subsec_nanos()))
        .unwrap_or((0, 0));
    fnv1a128(&mut hash, &modified.0.to_le_bytes());
    fnv1a128(&mut hash, &modified.1.to_le_bytes());
    cache_dir(data_dir).join(format!("{hash:032x}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Db, GameProfile, Tool};
    use crate::plan::PakCache;
    use crate::profiles::ProfileData;
    use crate::Paths;
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    fn test_core(data: &Path) -> Core {
        Core {
            paths: Arc::new(Paths::new(data.to_path_buf())),
            db: Db::default(),
            profile: ProfileData::default(),
            cache: PakCache::default(),
            nexus_user: None,
            recovery_warnings: Vec::new(),
            downloads: Default::default(),
        }
    }

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "s2mm-icons-{label}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn decode_data_url(value: &str) -> Vec<u8> {
        let encoded = value
            .strip_prefix("data:image/png;base64,")
            .expect("icon must be a PNG data URL");
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("icon data URL must contain valid base64")
    }

    #[test]
    fn missing_non_pe_and_unsupported_targets_return_no_icons() {
        let root = temp_root("fallback");
        let data = root.join("data");
        let tools_dir = root.join("tools");
        fs::create_dir_all(&tools_dir).unwrap();
        let missing = tools_dir.join("missing.exe");
        let text_exe = tools_dir.join("not-pe.exe");
        fs::write(&text_exe, b"not a PE executable").unwrap();
        let script = tools_dir.join("run.sh");
        fs::write(&script, b"#!/bin/sh\nexit 0\n").unwrap();
        let batch = tools_dir.join("run.bat");
        fs::write(&batch, b"@echo off\n").unwrap();

        let mut core = test_core(&data);
        core.db.settings.game_profile = Some(GameProfile {
            exe: missing.to_string_lossy().into_owned(),
            ..GameProfile::default()
        });
        for (id, path) in [
            ("text", &text_exe),
            ("script", &script),
            ("batch", &batch),
            ("missing", &missing),
        ] {
            core.db.tools.push(Tool {
                id: id.into(),
                name: id.into(),
                path: path.to_string_lossy().into_owned(),
                args: String::new(),
                work_dir: None,
                hidden: false,
            });
        }

        let icons = IconTargets::from_core(&core).collect();
        assert!(
            icons.is_empty(),
            "invalid targets must not produce icons: {icons:?}"
        );
        assert!(
            cache_entries(&cache_dir(&data)).is_empty(),
            "failed extraction must not leave cache entries"
        );
    }

    #[test]
    fn extracts_64px_png_for_configured_game_and_tools_and_skips_unconfigured_files() {
        let root = temp_root("success");
        let data = root.join("data");
        let game_root = root.join("game");
        fs::create_dir_all(&game_root).unwrap();
        let game_exe = game_root.join("Stalker2.exe");
        let tool_exe = root.join("tool.exe");
        let unconfigured = root.join("unconfigured.exe");
        let fixture = pe_fixture::pe_with_icon();
        fs::write(&game_exe, &fixture).unwrap();
        fs::write(&tool_exe, &fixture).unwrap();
        fs::write(&unconfigured, &fixture).unwrap();

        let mut core = test_core(&data);
        core.db.settings.game_profile = Some(GameProfile {
            root: game_root.to_string_lossy().into_owned(),
            exe: game_exe.to_string_lossy().into_owned(),
            ..GameProfile::default()
        });
        core.db.tools.push(Tool {
            id: "tool-1".into(),
            name: "Tool".into(),
            path: tool_exe.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: None,
            hidden: false,
        });

        let icons = IconTargets::from_core(&core).collect();
        let mut keys: Vec<&str> = icons.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["game", "tool-1"]);

        for key in ["game", "tool-1"] {
            let bytes = decode_data_url(&icons[key]);
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{key} must be PNG");
            let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!((width, height), (64, 64), "{key} must be 64x64");
        }

        let unconfigured_meta = fs::metadata(&unconfigured).unwrap();
        let unconfigured_cache = cache_file(&data, &unconfigured, &unconfigured_meta);
        assert!(
            !unconfigured_cache.exists(),
            "unconfigured executables must never be extracted"
        );
        let cache_count = fs::read_dir(cache_dir(&data))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
            .count();
        assert_eq!(cache_count, 2, "only configured targets should be cached");
    }

    #[test]
    fn reuses_cached_png_and_invalidates_when_metadata_changes() {
        let root = temp_root("cache");
        let data = root.join("data");
        let exe = root.join("cached.exe");
        fs::write(&exe, pe_fixture::pe_with_icon()).unwrap();
        let mut core = test_core(&data);
        core.db.settings.game_profile = Some(GameProfile {
            root: root.to_string_lossy().into_owned(),
            exe: exe.to_string_lossy().into_owned(),
            ..GameProfile::default()
        });

        let first = IconTargets::from_core(&core).collect();
        let first_bytes = decode_data_url(&first["game"]);
        let meta = fs::metadata(&exe).unwrap();
        let cached_path = cache_file(&data, &exe, &meta);
        assert!(
            cached_path.is_file(),
            "first extraction must populate cache"
        );
        assert_eq!(fs::read(&cached_path).unwrap(), first_bytes);

        // Seed the cache with a distinct PNG-shaped marker. A repeat call must
        // return it without extracting the executable again.
        let marker = b"\x89PNG\r\n\x1a\ncache-marker".to_vec();
        fs::write(&cached_path, &marker).unwrap();
        let second = IconTargets::from_core(&core).collect();
        assert_eq!(decode_data_url(&second["game"]), marker);

        // Changing the file length/mtime changes the cache key and re-extracts.
        let mut grown = pe_fixture::pe_with_icon();
        grown.extend_from_slice(&[0u8; 16]);
        fs::write(&exe, grown).unwrap();
        let third = IconTargets::from_core(&core).collect();
        let third_bytes = decode_data_url(&third["game"]);
        assert_ne!(third_bytes, marker);
        assert!(third_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let new_meta = fs::metadata(&exe).unwrap();
        assert_ne!(cache_file(&data, &exe, &new_meta), cached_path);
    }

    mod pe_fixture {
        const FILE_ALIGNMENT: usize = 0x200;
        const RESOURCE_RVA: u32 = 0x1000;
        const RESOURCE_SIZE: usize = 0x1000;
        const ICON_WIDTH: usize = 16;
        const ICON_HEIGHT: usize = 16;

        fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
            bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }

        fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }

        fn put_slice(bytes: &mut [u8], offset: usize, value: &[u8]) {
            bytes[offset..offset + value.len()].copy_from_slice(value);
        }

        fn dir_entry(rsrc: &mut [u8], dir: usize, index: usize, name: u32, target: u32) {
            put_u32(rsrc, dir + 16 + index * 8, name);
            put_u32(rsrc, dir + 16 + index * 8 + 4, target);
        }

        fn dir_header(rsrc: &mut [u8], dir: usize, id_entries: u16) {
            put_u16(rsrc, dir + 12, 0);
            put_u16(rsrc, dir + 14, id_entries);
        }

        fn dib_frame(color: [u8; 4]) -> Vec<u8> {
            let mask_row = (ICON_WIDTH + 31) / 32 * 4;
            let xor_size = ICON_WIDTH * ICON_HEIGHT * 4;
            let mask_size = mask_row * ICON_HEIGHT;
            let mut dib = vec![0u8; 40];
            put_u32(&mut dib, 0, 40);
            put_u32(&mut dib, 4, ICON_WIDTH as u32);
            put_u32(&mut dib, 8, (ICON_HEIGHT * 2) as u32);
            put_u16(&mut dib, 12, 1);
            put_u16(&mut dib, 14, 32);
            put_u32(&mut dib, 20, (xor_size + mask_size) as u32);
            for _ in 0..ICON_WIDTH * ICON_HEIGHT {
                dib.extend_from_slice(&color);
            }
            dib.extend(vec![0u8; mask_size]);
            dib
        }

        pub fn pe_with_icon() -> Vec<u8> {
            let mut rsrc = vec![0u8; RESOURCE_SIZE];
            // Root directory: RT_ICON (3) and RT_GROUP_ICON (14).
            dir_header(&mut rsrc, 0x00, 2);
            dir_entry(&mut rsrc, 0x00, 0, 3, 0x8000_0000 | 0x20);
            dir_entry(&mut rsrc, 0x00, 1, 14, 0x8000_0000 | 0x50);
            // Icon type directory: icon id 1 -> language directory.
            dir_header(&mut rsrc, 0x20, 1);
            dir_entry(&mut rsrc, 0x20, 0, 1, 0x8000_0000 | 0x38);
            // Icon language directory: language 1033 -> icon data entry.
            dir_header(&mut rsrc, 0x38, 1);
            dir_entry(&mut rsrc, 0x38, 0, 1033, 0x80);
            // Group icon type directory: group id 2 -> language directory.
            dir_header(&mut rsrc, 0x50, 1);
            dir_entry(&mut rsrc, 0x50, 0, 2, 0x8000_0000 | 0x68);
            // Group icon language directory -> group data entry.
            dir_header(&mut rsrc, 0x68, 1);
            dir_entry(&mut rsrc, 0x68, 0, 1033, 0x90);

            let image = dib_frame([0, 0, 255, 255]);
            let mut group = Vec::new();
            group.extend_from_slice(&0u16.to_le_bytes());
            group.extend_from_slice(&1u16.to_le_bytes());
            group.extend_from_slice(&1u16.to_le_bytes());
            group.extend_from_slice(&[ICON_WIDTH as u8, ICON_HEIGHT as u8, 0, 0]);
            group.extend_from_slice(&1u16.to_le_bytes());
            group.extend_from_slice(&32u16.to_le_bytes());
            group.extend_from_slice(&(image.len() as u32).to_le_bytes());
            group.extend_from_slice(&1u16.to_le_bytes());

            let image_offset = 0x100usize;
            let group_offset = (image_offset + image.len() + 3) & !3;
            assert!(group_offset + group.len() <= RESOURCE_SIZE);
            put_u32(&mut rsrc, 0x80, RESOURCE_RVA + image_offset as u32);
            put_u32(&mut rsrc, 0x84, image.len() as u32);
            put_u32(&mut rsrc, 0x90, RESOURCE_RVA + group_offset as u32);
            put_u32(&mut rsrc, 0x94, group.len() as u32);
            put_slice(&mut rsrc, image_offset, &image);
            put_slice(&mut rsrc, group_offset, &group);

            let optional_header_size = 0xe0u16;
            let section_header_offset = 0x80 + 4 + 20 + usize::from(optional_header_size);
            let mut bytes = vec![0u8; FILE_ALIGNMENT + RESOURCE_SIZE];
            put_slice(&mut bytes, 0, b"MZ");
            put_u32(&mut bytes, 0x3c, 0x80);
            put_slice(&mut bytes, 0x80, b"PE\0\0");
            put_u16(&mut bytes, 0x84, 0x14c);
            put_u16(&mut bytes, 0x86, 1);
            put_u16(&mut bytes, 0x94, optional_header_size);
            put_u16(&mut bytes, 0x96, 0x0102);
            let opt = 0x98;
            put_u16(&mut bytes, opt, 0x10b);
            put_u32(&mut bytes, opt + 0x20, RESOURCE_RVA);
            put_u32(&mut bytes, opt + 0x24, FILE_ALIGNMENT as u32);
            put_u32(&mut bytes, opt + 0x38, 0x2000 + RESOURCE_SIZE as u32);
            put_u32(&mut bytes, opt + 0x3c, FILE_ALIGNMENT as u32);
            put_u16(&mut bytes, opt + 0x44, 3);
            put_u32(&mut bytes, opt + 0x5c, 16);
            put_u32(&mut bytes, opt + 0x70, RESOURCE_RVA);
            put_u32(&mut bytes, opt + 0x74, RESOURCE_SIZE as u32);
            let section = section_header_offset;
            put_slice(&mut bytes, section, b".rsrc\0\0\0");
            put_u32(&mut bytes, section + 8, RESOURCE_SIZE as u32);
            put_u32(&mut bytes, section + 12, RESOURCE_RVA);
            put_u32(&mut bytes, section + 16, RESOURCE_SIZE as u32);
            put_u32(&mut bytes, section + 20, FILE_ALIGNMENT as u32);
            put_u32(&mut bytes, section + 36, 0x4000_0040);
            put_slice(&mut bytes, FILE_ALIGNMENT, &rsrc);
            bytes
        }
    }
}
