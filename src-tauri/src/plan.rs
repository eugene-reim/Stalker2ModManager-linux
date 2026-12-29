//! Turns the active profile into a concrete list of files to place in the game folder,
//! and finds conflicts between mods (same target file or same asset inside paks).

use crate::game::GameInfo;
use crate::layout::{resolve, resolve_selected, Classifier, ResolvedFile, TargetKind};
use crate::library;
use crate::profiles::{ProfileData, ProfileEntry};
use crate::model::{Db, ModEntry};
use crate::pak;
use crate::util::{file_meta, slugify};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Pseudo mod id for the writable Overwrite layer.
pub const OVERWRITE_MOD_ID: &str = "__overwrite__";

#[derive(Clone, Debug)]
pub struct PlannedFile {
    pub mod_id: String,
    pub src: PathBuf,
    pub logical: String,
    pub target: String,
    pub kind: TargetKind,
    pub size: u64,
    pub mtime: u64,
}

#[derive(Clone, Debug)]
pub struct PlannedDir {
    pub mod_id: String,
    pub target: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModPlanInfo {
    pub kinds: BTreeSet<TargetKind>,
    pub files: usize,
    /// Files of this mod that another mod overwrites at the same target path.
    #[serde(default)]
    pub covered: usize,
    /// Every file of this mod is overwritten by other active mods (MO2 "obsolete").
    #[serde(default)]
    pub fully_overwritten: bool,
    pub unmapped: Vec<String>,
    /// Unclassified files that the user chose to install at a custom path.
    pub forced: Vec<String>,
    /// Unclassified folders that the user chose to create.
    pub forced_dirs: Vec<String>,
}

#[derive(Default)]
pub struct Plan {
    pub files: Vec<PlannedFile>,
    pub dirs: Vec<PlannedDir>,
    /// (target, overridden mod, winning mod)
    pub overrides: Vec<(String, String, String)>,
    pub per_mod: HashMap<String, ModPlanInfo>,
    pub fingerprint: String,
}

/// Injection DLL names that proxy/loader DLLs commonly use next to the game
/// executable. Renaming a DLL only works when it was built for that name.
pub const INJECTION_NAMES: &[&str] = &[
    "version.dll",
    "dinput8.dll",
    "dxgi.dll",
    "winhttp.dll",
    "winmm.dll",
    "dsound.dll",
    "d3d11.dll",
    "d3d12.dll",
    "xinput1_3.dll",
    "xinput9_1_0.dll",
    "nvapi64.dll",
    "hid.dll",
    "iphlpapi.dll",
    "dwmapi.dll",
];

/// Returns the normalized name when it is a supported injection name.
pub fn injection_name(name: &str) -> Option<String> {
    let lower = name.trim().to_lowercase();
    INJECTION_NAMES.contains(&lower.as_str()).then_some(lower)
}

fn injection_for(entry: &ModEntry, logical: &str) -> Option<String> {
    entry
        .dll_targets
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(logical))
        .and_then(|(_, name)| injection_name(name))
}

fn apply_injection(entry: &ModEntry, game: &GameInfo, logical: &str, target: String, kind: TargetKind) -> String {
    match (kind, injection_for(entry, logical)) {
        (TargetKind::Binary, Some(name)) => {
            let prefix = format!("{}/", game.binaries_dir);
            match target.strip_prefix(&prefix) {
                Some(rest)
                    if !rest.is_empty()
                        && !rest.contains('/')
                        && !rest.contains('\\')
                        && rest.to_lowercase().ends_with(".dll") =>
                {
                    format!("{prefix}{name}")
                }
                _ => target,
            }
        }
        _ => target,
    }
}

/// Validates a game-relative path chosen for an unclassified file.
pub fn normalize_forced_target(value: &str) -> Option<String> {
    let value = value.trim().replace('\\', "/");
    if value.is_empty() || value.starts_with('/') || value.ends_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in value.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        parts.push(part);
    }
    let normalized = parts.join("/");
    (!normalized.is_empty()).then_some(normalized)
}

/// Default destination for a force-installed unclassified file.
pub fn default_forced_target(logical: &str) -> String {
    let logical = logical.replace('\\', "/");
    let logical = logical.trim_start_matches('/');
    if logical.to_ascii_lowercase().starts_with("stalker2/") {
        logical.to_string()
    } else {
        format!("Stalker2/{logical}")
    }
}

pub fn forced_file_value(entry: &ModEntry, logical: &str) -> Option<String> {
    entry
        .forced_files
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(logical))
        .map(|(_, value)| value.clone())
}

/// Target of a selected folder. Invalid stored values fall back to the default.
pub fn forced_dir_target(entry: &ModEntry, logical: &str) -> Option<String> {
    entry
        .forced_dirs
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(logical))
        .map(|(_, value)| normalize_forced_target(value).unwrap_or_else(|| default_forced_target(logical)))
}

/// Destination a file would get from the selected ancestor folders, ignoring
/// whether the file itself is selected. Used for the tree preview.
pub fn derived_forced_file_target(entry: &ModEntry, logical: &str) -> String {
    // Compare path components instead of byte offsets: lowercasing can change
    // the length of non-ASCII names, which would make byte slicing panic.
    let normalized = logical.replace('\\', "/");
    let mut parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
    let Some(file_name) = parts.pop() else { return default_forced_target(logical) };
    let mut best: Option<(usize, String)> = None;
    for (folder, raw) in &entry.forced_dirs {
        let folder = folder.replace('\\', "/");
        let folder_parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
        if folder_parts.is_empty() || folder_parts.len() >= parts.len() + 1 {
            continue;
        }
        let matches = parts[..folder_parts.len()]
            .iter()
            .zip(&folder_parts)
            .all(|(a, b)| a.to_lowercase() == b.to_lowercase());
        if !matches {
            continue;
        }
        let Some(folder_target) = normalize_forced_target(raw) else { continue };
        let mut suffix = parts[folder_parts.len()..].to_vec();
        suffix.push(file_name);
        let target = format!("{folder_target}/{}", suffix.join("/"));
        if best.as_ref().map(|(len, _)| folder_parts.len() > *len).unwrap_or(true) {
            best = Some((folder_parts.len(), target));
        }
    }
    best.map(|(_, target)| target).unwrap_or_else(|| default_forced_target(logical))
}

/// Resolves the destination for a selected unclassified file: explicit target,
/// then the closest selected ancestor folder, then the default.
pub fn resolve_forced_file_target(entry: &ModEntry, logical: &str) -> Option<String> {
    let value = forced_file_value(entry, logical)?;
    let explicit = value.trim();
    if !explicit.is_empty() {
        if let Some(target) = normalize_forced_target(explicit) {
            return Some(target);
        }
    }
    Some(derived_forced_file_target(entry, logical))
}

fn has_p_suffix(stem: &str) -> bool {
    let s = stem.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
    s.ends_with("_p")
}

pub fn pak_target(game: &GameInfo, prio: usize, mod_name: &str, file: &str, add_p: bool) -> String {
    let path = Path::new(file);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = crate::util::ext_lower(file);
    let suffix = if add_p && !has_p_suffix(&stem) { "_P" } else { "" };
    format!("{}/{:03}_{}_{}{}.{}", game.mods_dir, prio, slugify(mod_name, 20), stem, suffix, ext)
}

/// Infers a target kind from a game-relative target path.
fn target_kind(target: &str) -> TargetKind {
    let lower = target.to_lowercase();
    let ext = crate::util::ext_lower(target);
    if lower.starts_with("stalker2/mods/") {
        TargetKind::ZoneKit
    } else if lower.starts_with("stalker2/binaries/win64/") {
        if ext == "asi" { TargetKind::Asi } else { TargetKind::Binary }
    } else if crate::archive::PAK_EXTS.contains(&ext.as_str()) {
        TargetKind::Pak
    } else if ext == "asi" {
        TargetKind::Asi
    } else if ext == "dll" {
        TargetKind::Binary
    } else {
        TargetKind::GameFile
    }
}

struct RootLayoutFile {
    src: PathBuf,
    logical: String,
    mapped: bool,
}

fn resolve_root_layout_files(
    files_dir: &Path,
    entry: &ModEntry,
    include_excluded: bool,
) -> Vec<RootLayoutFile> {
    let mut files = Vec::new();
    for item in walkdir::WalkDir::new(files_dir).into_iter().flatten() {
        if !item.file_type().is_file() {
            continue;
        }
        let root_rel = crate::util::rel_path(files_dir, item.path());
        if root_rel.is_empty() {
            continue;
        }
        if root_rel.eq_ignore_ascii_case("meta.ini")
            || root_rel
                .split('/')
                .any(|part| part.to_ascii_lowercase().starts_with(".s2mm-"))
        {
            continue;
        }
        let (logical, mapped) = match crate::roots::root_path_to_virtual(&root_rel) {
            Ok(logical) => (logical, true),
            Err(_) => (root_rel, false),
        };
        if !include_excluded
            && entry
                .excluded_files
                .iter()
                .any(|excluded| excluded.eq_ignore_ascii_case(&logical))
        {
            continue;
        }
        files.push(RootLayoutFile {
            src: item.path().to_path_buf(),
            logical,
            mapped,
        });
    }
    files.sort_by(|a, b| a.logical.to_lowercase().cmp(&b.logical.to_lowercase()));
    files
}

/// Resolves selected files for a mod regardless of its layout. Root-layout entries
/// use the shared root table; logical-layout entries keep the existing Classifier layout.
pub fn resolve_mod_files(files_dir: &Path, entry: &ModEntry, include_excluded: bool) -> Vec<ResolvedFile> {
    if entry.root_layout {
        resolve_root_layout_files(files_dir, entry, include_excluded)
            .into_iter()
            .filter(|file| file.mapped)
            .map(|file| ResolvedFile {
                src: file.src,
                logical: file.logical,
            })
            .collect()
    } else if include_excluded {
        resolve_selected(files_dir, entry)
    } else {
        resolve(files_dir, entry)
    }
}

/// Plans one mod as if it were enabled (used for details view too).
pub fn plan_mod(db: &Db, game: &GameInfo, mods_root: &Path, mod_id: &str, prio: usize) -> (Vec<PlannedFile>, ModPlanInfo) {
    let (files, _, info) = plan_mod_full(db, game, mods_root, mod_id, prio, false);
    (files, info)
}

/// Plans one mod. `include_excluded` keeps files the user excluded; the normal
/// plan omits them, while the file list needs them to offer re-enabling.
pub fn plan_mod_with(
    db: &Db,
    game: &GameInfo,
    mods_root: &Path,
    mod_id: &str,
    prio: usize,
    include_excluded: bool,
) -> (Vec<PlannedFile>, ModPlanInfo) {
    let (files, _, info) = plan_mod_full(db, game, mods_root, mod_id, prio, include_excluded);
    (files, info)
}

pub fn plan_mod_full(
    db: &Db,
    game: &GameInfo,
    mods_root: &Path,
    mod_id: &str,
    prio: usize,
    include_excluded: bool,
) -> (Vec<PlannedFile>, Vec<PlannedDir>, ModPlanInfo) {
    let mut info = ModPlanInfo::default();
    let mut out = Vec::new();
    let mut out_dirs = Vec::new();
    let Some(entry) = db.find_mod(mod_id) else { return (out, out_dirs, info) };
    let files_dir = library::mod_content_dir(mods_root, mod_id);
    let root_resolved = entry.root_layout.then(|| resolve_root_layout_files(&files_dir, entry, include_excluded));
    let files: Vec<ResolvedFile> = match &root_resolved {
        Some(root_files) => root_files
            .iter()
            .map(|file| ResolvedFile { src: file.src.clone(), logical: file.logical.clone() })
            .collect(),
        None if include_excluded => resolve_selected(&files_dir, entry),
        None => resolve(&files_dir, entry),
    };
    let preserve = db.settings.preserve_structure;
    let classifier = Classifier::new_with_layout(game, &files, &entry.name, &entry.layout.root, preserve);
    for (index, f) in files.into_iter().enumerate() {
        // Generated patches deploy at the target of the mod they patch, regardless of
        // their own archive layout. This makes the VFS layer choose exactly one file.
        if let Some(target) = entry
            .fixed_targets
            .iter()
            .find(|(logical, _)| logical.eq_ignore_ascii_case(&f.logical))
            .map(|(_, target)| target.clone())
        {
            let kind = target_kind(&target);
            let (size, mtime) = file_meta(&f.src);
            info.kinds.insert(kind);
            info.files += 1;
            out.push(PlannedFile { mod_id: mod_id.into(), src: f.src, logical: f.logical, target, kind, size, mtime });
            continue;
        }
        if entry.root_layout {
            let mapped = root_resolved.as_ref().is_some_and(|files| files[index].mapped);
            if mapped {
                let target = f.logical.clone();
                let kind = target_kind(&target);
                let target = apply_injection(entry, game, &f.logical, target, kind);
                let (size, mtime) = file_meta(&f.src);
                info.kinds.insert(kind);
                info.files += 1;
                out.push(PlannedFile { mod_id: mod_id.into(), src: f.src, logical: f.logical, target, kind, size, mtime });
            } else if let Some(target) = resolve_forced_file_target(entry, &f.logical) {
                let (size, mtime) = file_meta(&f.src);
                info.kinds.insert(TargetKind::GameFile);
                info.files += 1;
                info.forced.push(f.logical.clone());
                out.push(PlannedFile { mod_id: mod_id.into(), src: f.src, logical: f.logical, target, kind: TargetKind::GameFile, size, mtime });
            } else {
                info.unmapped.push(f.logical);
            }
            continue;
        }
        match classifier.classify(&f.logical) {
            Some((target, kind)) => {
                // Flat mode keeps the old behaviour: one numbered pak name in ~mods.
                // Preserve mode keeps the archive's folders and names instead.
                let pakish = crate::archive::PAK_EXTS.contains(&crate::util::ext_lower(&target).as_str());
                let flat_pak = !preserve && (kind == TargetKind::Pak || (kind == TargetKind::ZoneKit && pakish));
                let target = if flat_pak {
                    let file = target.rsplit('/').next().unwrap_or(&target).to_string();
                    pak_target(game, prio, &entry.name, &file, db.settings.add_p_suffix)
                } else {
                    target
                };
                // A user-chosen injection name only applies to root DLLs next to
                // the executable; nested binaries keep their original path.
                let target = apply_injection(entry, game, &f.logical, target, kind);
                let (size, mtime) = file_meta(&f.src);
                info.kinds.insert(kind);
                info.files += 1;
                out.push(PlannedFile { mod_id: mod_id.into(), src: f.src, logical: f.logical, target, kind, size, mtime });
            }
            None => {
                if let Some(target) = resolve_forced_file_target(entry, &f.logical) {
                    let (size, mtime) = file_meta(&f.src);
                    info.kinds.insert(TargetKind::GameFile);
                    info.files += 1;
                    info.forced.push(f.logical.clone());
                    out.push(PlannedFile { mod_id: mod_id.into(), src: f.src, logical: f.logical, target, kind: TargetKind::GameFile, size, mtime });
                } else {
                    info.unmapped.push(f.logical);
                }
            }
        }
    }
    for logical in entry.forced_dirs.keys() {
        let target = forced_dir_target(entry, logical).unwrap_or_else(|| default_forced_target(logical));
        info.forced_dirs.push(logical.clone());
        out_dirs.push(PlannedDir { mod_id: mod_id.into(), target });
    }
    (out, out_dirs, info)
}

/// Finds an Ultimate ASI Loader in the planned winners or the current game
/// folder. Candidate DLL names alone are not enough: UE4SS also uses proxies.
pub fn find_asi_loader(game: &GameInfo, plan: &Plan) -> Option<String> {
    let prefix = format!("{}/", game.binaries_dir);
    for candidate in crate::game::ASI_LOADER_NAMES {
        for file in &plan.files {
            let Some(name) = file.target.strip_prefix(&prefix) else { continue };
            if !name.contains('/') && name.eq_ignore_ascii_case(candidate) && crate::game::is_ultimate_asi_loader(&file.src) {
                return Some(candidate.to_string());
            }
        }
        let path = game.abs(&format!("{}/{}", game.binaries_dir, candidate));
        if crate::game::is_ultimate_asi_loader(&path) {
            return Some(candidate.to_string());
        }
    }
    None
}

/// Plan without the Overwrite layer. Used by tests and callers that do not have
/// a writable Overwrite context.
#[allow(dead_code)]
pub fn build(db: &Db, profile: &ProfileData, game: &GameInfo, mods_root: &Path) -> Plan {
    build_with_overwrite(db, profile, game, mods_root, None)
}

fn overwrite_kind(target: &str) -> TargetKind {
    target_kind(target)
}

fn overwrite_ignored(path: &Path) -> bool {
    // VFS bookkeeping (whiteouts) lives inside Overwrite but is not a mod file.
    if path.components().any(|part| {
        part.as_os_str()
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with(".s2mm-")
    }) {
        return true;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name == ".ds_store" || name == "thumbs.db" {
        return true;
    }
    if path.components().any(|part| part.as_os_str().to_string_lossy().eq_ignore_ascii_case("__macosx")) {
        return true;
    }
    crate::layout::is_checksum_metadata(&name)
}

/// Builds a plan from the profile and appends the Overwrite layer as the
/// highest-priority pseudo mod. `overwrite` is the absolute `<data>/overwrite`.
pub fn build_with_overwrite(
    db: &Db,
    profile: &ProfileData,
    game: &GameInfo,
    mods_root: &Path,
    overwrite: Option<&Path>,
) -> Plan {
    let mut plan = Plan::default();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut dir_index: BTreeSet<String> = BTreeSet::new();
    let mut prio = 0usize;
    for entry in &profile.entries {
        let ProfileEntry::Mod { id, enabled } = entry else {
            continue;
        };
        prio += 1;
        let (files, dirs, info) = plan_mod_full(db, game, mods_root, id, prio, false);
        plan.per_mod.insert(id.clone(), info);
        if !enabled {
            continue;
        }
        for f in files {
            let key = f.target.to_lowercase();
            match index.get(&key) {
                Some(&at) => {
                    let loser = plan.files[at].mod_id.clone();
                    if loser != f.mod_id {
                        if let Some(info) = plan.per_mod.get_mut(&loser) {
                            info.covered += 1;
                        }
                        plan.overrides.push((f.target.clone(), loser, f.mod_id.clone()));
                    }
                    plan.files[at] = f;
                }
                None => {
                    index.insert(key, plan.files.len());
                    plan.files.push(f);
                }
            }
        }
        for dir in dirs {
            if dir_index.insert(dir.target.to_lowercase()) {
                plan.dirs.push(dir);
            }
        }
    }

    if let Some(root) = overwrite.filter(|root| root.is_dir()) {
        plan.per_mod.entry(OVERWRITE_MOD_ID.into()).or_default();
        // Dry-run planning is read-only: keep an unmigrated legacy Overwrite
        // visible until the next real command migrates it.
        let root_keyed = crate::roots::overwrite_is_root_keyed(root);
        for entry in walkdir::WalkDir::new(root).into_iter().flatten() {
            if !entry.file_type().is_file() || overwrite_ignored(entry.path()) {
                continue;
            }
            let storage_rel = crate::util::rel_path(root, entry.path()).replace('\\', "/");
            if storage_rel.is_empty() {
                continue;
            }
            let target = if root_keyed {
                let Ok(target) = crate::roots::overwrite_virtual(&storage_rel) else {
                    continue;
                };
                target
            } else {
                storage_rel
            };
            let kind = overwrite_kind(&target);
            let (size, mtime) = file_meta(entry.path());
            let file = PlannedFile {
                mod_id: OVERWRITE_MOD_ID.into(),
                src: entry.path().to_path_buf(),
                logical: target.clone(),
                target: target.clone(),
                kind,
                size,
                mtime,
            };
            if let Some(info) = plan.per_mod.get_mut(OVERWRITE_MOD_ID) {
                info.files += 1;
                info.kinds.insert(kind);
            }
            let key = target.to_lowercase();
            match index.get(&key) {
                Some(&at) => {
                    let loser = plan.files[at].mod_id.clone();
                    if loser != OVERWRITE_MOD_ID {
                        if let Some(info) = plan.per_mod.get_mut(&loser) {
                            info.covered += 1;
                        }
                        plan.overrides.push((target, loser, OVERWRITE_MOD_ID.into()));
                    }
                    plan.files[at] = file;
                }
                None => {
                    index.insert(key, plan.files.len());
                    plan.files.push(file);
                }
            }
        }
    }

    // MO2-style "obsolete": an enabled mod whose every deployable file loses to a
    // higher-priority mod. Asset conflicts inside different paks are reported
    // separately and do not make a mod obsolete.
    for entry in &profile.entries {
        let ProfileEntry::Mod { id, enabled } = entry else {
            continue;
        };
        if let Some(info) = plan.per_mod.get_mut(id) {
            info.fully_overwritten = *enabled && info.files > 0 && info.covered >= info.files;
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut keys: Vec<_> = plan.files.iter().map(|f| (&f.target, &f.src, f.size, f.mtime)).collect();
    keys.sort();
    keys.hash(&mut h);
    let mut dir_keys: Vec<_> = plan.dirs.iter().map(|d| (&d.target, &d.mod_id)).collect();
    dir_keys.sort();
    dir_keys.hash(&mut h);
    plan.fingerprint = format!("{:016x}", h.finish());
    plan
}

/// Cached pak indexes, keyed by path and invalidated by size/mtime.
#[derive(Default)]
pub struct PakCache {
    entries: HashMap<PathBuf, (u64, u64, Result<Arc<Vec<String>>, String>)>,
}

impl PakCache {
    pub fn assets(&mut self, path: &Path) -> Result<Arc<Vec<String>>, String> {
        let (size, mtime) = file_meta(path);
        if let Some((s, m, r)) = self.entries.get(path) {
            if *s == size && *m == mtime {
                return r.clone();
            }
        }
        let r = pak::list_assets(path).map(Arc::new).map_err(|e| format!("{e:#}"));
        self.entries.insert(path.to_path_buf(), (size, mtime, r.clone()));
        r
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ConflictPair {
    pub winner: String,
    pub loser: String,
    pub count: usize,
    /// Up to 500 example paths.
    pub items: Vec<String>,
    /// "asset" (inside paks) or "file" (same file in the game folder).
    pub kind: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ConflictError {
    pub mod_id: String,
    pub file: String,
    pub error: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModConflicts {
    /// Assets/files this mod overrides in other mods.
    pub wins: usize,
    /// Assets/files of this mod that are overridden by other mods.
    pub loses: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConflictReport {
    pub pairs: Vec<ConflictPair>,
    pub errors: Vec<ConflictError>,
    pub per_mod: BTreeMap<String, ModConflicts>,
}

fn ignored_asset(a: &str) -> bool {
    a.ends_with("assetregistry.bin") || a.ends_with(".ushaderbytecode") || a.ends_with("/pipelinecaches")
}

pub fn conflicts(plan: &Plan, cache: &mut PakCache) -> ConflictReport {
    let mut report = ConflictReport::default();
    // asset (lowercase) -> (display path, mods in priority order)
    let mut assets: HashMap<String, (String, Vec<String>)> = HashMap::new();
    for f in plan.files.iter().filter(|f| matches!(f.kind, TargetKind::Pak | TargetKind::ZoneKit)) {
        match cache.assets(&f.src) {
            Ok(list) => {
                for a in list.iter() {
                    let key = a.to_lowercase();
                    if ignored_asset(&key) {
                        continue;
                    }
                    let e = assets.entry(key).or_insert_with(|| (a.clone(), Vec::new()));
                    if e.1.last() != Some(&f.mod_id) {
                        e.1.retain(|m| m != &f.mod_id);
                        e.1.push(f.mod_id.clone());
                    }
                }
            }
            Err(error) => report.errors.push(ConflictError {
                mod_id: f.mod_id.clone(),
                file: f.logical.clone(),
                error,
            }),
        }
    }

    let mut pairs: BTreeMap<(String, String, &'static str), Vec<String>> = BTreeMap::new();
    for (display, mods) in assets.into_values() {
        if mods.len() < 2 {
            continue;
        }
        let winner = mods.last().unwrap();
        for loser in &mods[..mods.len() - 1] {
            pairs.entry((winner.clone(), loser.clone(), "asset")).or_default().push(display.clone());
        }
    }
    for (target, loser, winner) in &plan.overrides {
        pairs.entry((winner.clone(), loser.clone(), "file")).or_default().push(target.clone());
    }
    for ((winner, loser, kind), mut items) in pairs {
        items.sort();
        let count = items.len();
        report.per_mod.entry(winner.clone()).or_default().wins += count;
        report.per_mod.entry(loser.clone()).or_default().loses += count;
        items.truncate(500);
        report.pairs.push(ConflictPair { winner, loser, count, items, kind: kind.into() });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;

    fn game() -> GameInfo {
        GameInfo {
            path: "C:/Game".into(),
            platform: Platform::Steam,
            valid: true,
            binaries_dir: "Stalker2/Binaries/Win64".into(),
            mods_dir: "Stalker2/Content/Paks/~mods".into(),
            ue4ss_mods_dir: "Stalker2/Binaries/Win64/ue4ss/Mods".into(),
            ue4ss_installed: true,
            exe: None,
            config_dir: None,
            build: None,
        }
    }

    #[test]
    fn detects_asi_loader_signature_in_plan_sources() {
        let root = std::env::temp_dir().join(format!("s2mm-asi-loader-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("game/Stalker2/Binaries/Win64")).unwrap();
        let dsound = root.join("dsound.dll");
        std::fs::write(&dsound, b"MZ\x00IsUltimateASILoader\x00").unwrap();
        let game = GameInfo { path: root.join("game").to_string_lossy().into_owned(), ..game() };
        let plan = Plan {
            files: vec![PlannedFile {
                mod_id: "dsound-x64(1)".into(),
                src: dsound.clone(),
                logical: "dsound.dll".into(),
                target: "Stalker2/Binaries/Win64/dsound.dll".into(),
                kind: TargetKind::Binary,
                size: 0,
                mtime: 0,
            }],
            ..Plan::default()
        };
        assert_eq!(find_asi_loader(&game, &plan).as_deref(), Some("dsound.dll"));

        std::fs::write(&dsound, b"MZ\x00UE4SS proxy\x00").unwrap();
        assert_eq!(find_asi_loader(&game, &plan), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn overwrite_wins_and_changes_fingerprint() {
        let root = std::env::temp_dir().join(format!("s2mm-overwrite-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods = root.join("mods");
        let files = mods.join("m");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(files.join("a.pak"), b"mod").unwrap();
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "m", "name": "M", "installedAt": 0, "updatedAt": 0,
            "layout": { "root": "", "fomod": false, "base": [{ "src": "a.pak", "dest": "a.pak", "priority": 0 }], "groups": [] }
        }))
        .unwrap();
        let mut db = Db::default();
        db.mods.push(entry);
        let profile = ProfileData {
            entries: vec![ProfileEntry::Mod { id: "m".into(), enabled: true }],
            ..Default::default()
        };

        let overwrite = root.join("overwrite");
        let overwrite_file = overwrite.join("~mods/a.pak");
        std::fs::create_dir_all(overwrite_file.parent().unwrap()).unwrap();
        std::fs::write(&overwrite_file, b"overwrite").unwrap();
        let game = GameInfo { path: root.join("game").to_string_lossy().into_owned(), ..game() };
        std::fs::create_dir_all(game.abs("Stalker2/Content/Paks")).unwrap();

        let plain = build(&db, &profile, &game, &mods);
        let plan = build_with_overwrite(&db, &profile, &game, &mods, Some(&overwrite));
        assert_ne!(plain.fingerprint, plan.fingerprint);
        let winner = plan.files.iter().find(|f| f.target == "Stalker2/Content/Paks/~mods/a.pak").unwrap();
        assert_eq!(winner.mod_id, OVERWRITE_MOD_ID);
        assert_eq!(winner.src, overwrite_file);
        assert_eq!(winner.logical, "Stalker2/Content/Paks/~mods/a.pak");
        assert!(plan.per_mod.contains_key(OVERWRITE_MOD_ID));
        assert_eq!(plan.per_mod.get(OVERWRITE_MOD_ID).unwrap().files, 1);
        assert_eq!(plan.per_mod.get("m").unwrap().covered, 1);
        assert!(plan.overrides.iter().any(|(target, loser, winner)| {
            target == "Stalker2/Content/Paks/~mods/a.pak" && loser == "m" && winner == OVERWRITE_MOD_ID
        }));

        assert!(!game.abs("Stalker2/Content/Paks/~mods/a.pak").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn overwrite_maps_all_three_roots_and_hides_internal_files() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-overwrite-plan-roots-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let overwrite = root.join("overwrite");
        for rel in [
            "~mods/Wrapper/Mod_P.pak",
            "Win64/ue4ss/Mods/X/Scripts/main.lua",
            "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
            ".s2mm-layout",
            ".s2mm-whiteout/Stalker2/Content/GameLite/GameData.cfg",
            "UnknownRoot/stray.txt",
        ] {
            let path = overwrite.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"data").unwrap();
        }
        let game = game();
        let plan =
            build_with_overwrite(&Db::default(), &ProfileData::default(), &game, &root.join("mods"), Some(&overwrite));
        let targets: BTreeMap<&str, &PlannedFile> =
            plan.files.iter().map(|f| (f.target.as_str(), f)).collect();
        assert_eq!(
            plan.files.len(),
            3,
            "{:?}",
            plan.files.iter().map(|f| &f.target).collect::<Vec<_>>()
        );
        for target in [
            "Stalker2/Content/Paks/~mods/Wrapper/Mod_P.pak",
            "Stalker2/Binaries/Win64/ue4ss/Mods/X/Scripts/main.lua",
            "Stalker2/Content/GameLite/GameData.cfg",
        ] {
            let file = targets[target];
            assert_eq!(file.mod_id, OVERWRITE_MOD_ID);
            assert_eq!(file.logical, target);
            assert_eq!(
                file.src,
                overwrite.join(crate::roots::overwrite_rel(target).unwrap())
            );
        }
        assert_eq!(
            targets["Stalker2/Content/Paks/~mods/Wrapper/Mod_P.pak"].kind,
            TargetKind::Pak
        );
        assert_eq!(
            targets["Stalker2/Binaries/Win64/ue4ss/Mods/X/Scripts/main.lua"].kind,
            TargetKind::Binary
        );
        assert_eq!(
            targets["Stalker2/Content/GameLite/GameData.cfg"].kind,
            TargetKind::GameFile
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn plan_maps_unmigrated_legacy_overwrite_read_only() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-overwrite-plan-legacy-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let overwrite = root.join("overwrite");
        for (rel, bytes) in [
            (
                "Stalker2/Content/Paks/~mods/a.pak",
                b"pak".as_slice(),
            ),
            ("Stalker2/Binaries/Win64/dwmapi.dll", b"dll".as_slice()),
            ("Custom/Readme.txt", b"readme".as_slice()),
            (".S2MM-internal", b"secret".as_slice()),
            ("Custom/.S2MM-nested", b"secret".as_slice()),
        ] {
            let path = overwrite.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
        }
        let plan = build_with_overwrite(&Db::default(), &ProfileData::default(), &game(), &root.join("mods"), Some(&overwrite));
        let targets: BTreeMap<&str, &PlannedFile> =
            plan.files.iter().map(|f| (f.target.as_str(), f)).collect();
        assert_eq!(
            plan.files.len(),
            3,
            "{:?}",
            plan.files.iter().map(|f| &f.target).collect::<Vec<_>>()
        );
        assert_eq!(
            targets["Stalker2/Content/Paks/~mods/a.pak"].kind,
            TargetKind::Pak
        );
        assert_eq!(
            targets["Stalker2/Binaries/Win64/dwmapi.dll"].kind,
            TargetKind::Binary
        );
        assert_eq!(
            targets["Custom/Readme.txt"].kind,
            TargetKind::GameFile
        );
        assert!(overwrite.join("Stalker2/Content/Paks/~mods/a.pak").is_file());
        assert!(overwrite.join("Stalker2/Binaries/Win64/dwmapi.dll").is_file());
        assert!(overwrite.join("Custom/Readme.txt").is_file());
        assert!(overwrite.join(".S2MM-internal").is_file());
        assert!(overwrite.join("Custom/.S2MM-nested").is_file());
        assert!(!overwrite.join(".s2mm-layout").exists());
        assert!(!overwrite.join("~mods").exists());
        assert!(!overwrite.join("Win64").exists());
        assert!(!overwrite.join("GameRoot").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn root_layout_mods_map_files_directly_across_all_three_roots() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-root-layout-plan-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mods = root.join("mods");
        let files = mods.join("m");
        for rel in [
            "~mods/Wrapper/Mod_P.pak",
            "Win64/dwmapi.dll",
            "Win64/plugin.ini",
            "Win64/plugin.asi",
            "Win64/ue4ss/Mods/LuaTweaks/Scripts/main.lua",
            "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
            "GameRoot/Stalker2/Mods/plugin_mod.asi",
            "GameRoot/Stalker2/Mods/plugin_mod.dll",
            "UnknownRoot/ignored.txt",
        ] {
            let path = files.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"data").unwrap();
        }
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "m",
            "name": "Rooted",
            "installedAt": 0,
            "updatedAt": 0,
            "rootLayout": true,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap();
        let mut db = Db::default();
        db.mods.push(entry);

        let (planned, info) = plan_mod(&db, &game(), &mods, "m", 1);
        let by_target: BTreeMap<&str, &PlannedFile> =
            planned.iter().map(|f| (f.target.as_str(), f)).collect();
        assert_eq!(
            planned.len(),
            8,
            "{:?}",
            planned.iter().map(|f| &f.target).collect::<Vec<_>>()
        );

        let pak = by_target["Stalker2/Content/Paks/~mods/Wrapper/Mod_P.pak"];
        assert_eq!(pak.kind, TargetKind::Pak);
        assert_eq!(pak.logical, pak.target);

        let dll = by_target["Stalker2/Binaries/Win64/dwmapi.dll"];
        assert_eq!(dll.kind, TargetKind::Binary);
        assert_eq!(dll.logical, dll.target);

        let lua = by_target["Stalker2/Binaries/Win64/ue4ss/Mods/LuaTweaks/Scripts/main.lua"];
        assert_eq!(lua.kind, TargetKind::Binary);
        assert_eq!(lua.logical, lua.target);

        let ini = by_target["Stalker2/Binaries/Win64/plugin.ini"];
        assert_eq!(ini.kind, TargetKind::Binary);
        let asi = by_target["Stalker2/Binaries/Win64/plugin.asi"];
        assert_eq!(asi.kind, TargetKind::Asi);

        let mod_asi = by_target["Stalker2/Mods/plugin_mod.asi"];
        assert_eq!(mod_asi.kind, TargetKind::ZoneKit);
        assert_eq!(mod_asi.logical, mod_asi.target);
        let mod_dll = by_target["Stalker2/Mods/plugin_mod.dll"];
        assert_eq!(mod_dll.kind, TargetKind::ZoneKit);
        assert_eq!(mod_dll.logical, mod_dll.target);

        // Root-layout kinds must match the logical-layout Classifier.
        let classifier_paths = [
            "Stalker2/Binaries/Win64/ue4ss/Mods/LuaTweaks/Scripts/main.lua",
            "Stalker2/Binaries/Win64/plugin.ini",
            "Stalker2/Binaries/Win64/plugin.asi",
            "Stalker2/Mods/plugin_mod.asi",
            "Stalker2/Mods/plugin_mod.dll",
        ];
        let classifier_files: Vec<ResolvedFile> = classifier_paths
            .iter()
            .map(|logical| ResolvedFile {
                src: PathBuf::new(),
                logical: (*logical).to_string(),
            })
            .collect();
        let test_game = game();
        let classifier = Classifier::new_with_layout(&test_game, &classifier_files, "Rooted", "", true);
        for (logical, planned_kind) in [
            (classifier_paths[0], lua.kind),
            (classifier_paths[1], ini.kind),
            (classifier_paths[2], asi.kind),
            (classifier_paths[3], mod_asi.kind),
            (classifier_paths[4], mod_dll.kind),
        ] {
            let (_, kind) = classifier.classify(logical).expect(logical);
            assert_eq!(kind, planned_kind, "classifier kind for {logical}");
        }

        let game_file = by_target["Stalker2/Content/GameLite/GameData.cfg"];
        assert_eq!(game_file.kind, TargetKind::GameFile);
        assert_eq!(game_file.logical, game_file.target);

        assert_eq!(info.unmapped, vec!["UnknownRoot/ignored.txt".to_string()]);
        assert!(info.forced.is_empty());

        // Unmapped invalid-root files remain forceable and use the displayed path.
        db.find_mod_mut("m").unwrap().forced_files.insert(
            "UnknownRoot/ignored.txt".into(),
            "Stalker2/Custom/Forced.txt".into(),
        );
        let (forced, info) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(forced
            .iter()
            .any(|f| f.target == "Stalker2/Custom/Forced.txt"));
        assert_eq!(info.forced, vec!["UnknownRoot/ignored.txt".to_string()]);
        assert!(info.unmapped.is_empty());
        db.find_mod_mut("m").unwrap().forced_files.clear();

        db.find_mod_mut("m")
            .unwrap()
            .excluded_files
            .insert("UnknownRoot/ignored.txt".into());
        let (_, info) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(
            info.unmapped.is_empty(),
            "excluded unmapped path must not be reported"
        );
        db.find_mod_mut("m").unwrap().excluded_files.clear();

        // User-confirmed DLL injection names still apply to root DLLs.
        db.find_mod_mut("m")
            .unwrap()
            .dll_targets
            .insert("Stalker2/Binaries/Win64/dwmapi.dll".into(), "version.dll".into());
        let (renamed, _) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(renamed
            .iter()
            .any(|f| f.target == "Stalker2/Binaries/Win64/version.dll"));
        assert!(!renamed
            .iter()
            .any(|f| f.target == "Stalker2/Binaries/Win64/dwmapi.dll"));
        db.find_mod_mut("m").unwrap().dll_targets.clear();

        // Exclusions use the displayed game-relative logical path.
        db.find_mod_mut("m")
            .unwrap()
            .excluded_files
            .insert("Stalker2/Content/GameLite/GameData.cfg".into());
        let (filtered, _) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(filtered
            .iter()
            .all(|f| f.target != "Stalker2/Content/GameLite/GameData.cfg"));
        let (with_excluded, _) = plan_mod_with(&db, &game(), &mods, "m", 1, true);
        assert!(with_excluded
            .iter()
            .any(|f| f.target == "Stalker2/Content/GameLite/GameData.cfg"));

        // Fixed targets still take precedence over the root mapping.
        db.find_mod_mut("m").unwrap().excluded_files.clear();
        db.find_mod_mut("m").unwrap().fixed_targets.insert(
            "Stalker2/Content/Paks/~mods/Wrapper/Mod_P.pak".into(),
            "Stalker2/Custom/Moved.pak".into(),
        );
        let (fixed, _) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(fixed
            .iter()
            .any(|f| f.target == "Stalker2/Custom/Moved.pak"));
        assert!(!fixed
            .iter()
            .any(|f| f.target == "Stalker2/Content/Paks/~mods/Wrapper/Mod_P.pak"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn validates_forced_targets() {
        assert_eq!(normalize_forced_target("Stalker2/foo/bar.txt").as_deref(), Some("Stalker2/foo/bar.txt"));
        assert_eq!(normalize_forced_target("Stalker2//foo\\bar.txt").as_deref(), Some("Stalker2/foo/bar.txt"));
        assert!(normalize_forced_target("../escape.txt").is_none());
        assert!(normalize_forced_target("/absolute.txt").is_none());
        assert!(normalize_forced_target("C:/Windows/file.txt").is_none());
        assert!(normalize_forced_target("folder/").is_none());
        assert!(normalize_forced_target("").is_none());
    }

    #[test]
    fn derives_default_targets() {
        assert_eq!(default_forced_target("Organized Stalker Data/README.txt"), "Stalker2/Organized Stalker Data/README.txt");
        assert_eq!(default_forced_target("/Stalker2/Data/file.cfg"), "Stalker2/Data/file.cfg");
    }

    #[test]
    fn plans_forced_unclassified_file() {
        let root = std::env::temp_dir().join(format!("s2mm-forced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods = root.join("mods");
        let files = mods.join("m");
        std::fs::create_dir_all(files.join("Organized Stalker Data")).unwrap();
        std::fs::write(files.join("Organized Stalker Data/README.txt"), b"readme").unwrap();
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "m",
            "name": "Organized",
            "version": null,
            "author": null,
            "summary": null,
            "installedAt": 0,
            "updatedAt": 0,
            "archiveName": null,
            "nexus": null,
            "pictureUrl": null,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [{ "src": "Organized Stalker Data/README.txt", "dest": "Organized Stalker Data/README.txt", "priority": 0 }],
                "groups": []
            },
            "forcedFiles": { "Organized Stalker Data/README.txt": "Stalker2/Custom/README.txt" }
        }))
        .unwrap();
        let mut db = Db::default();
        db.mods.push(entry);

        let (files, info) = plan_mod(&db, &game(), &mods, "m", 1);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].target, "Stalker2/Custom/README.txt");
        assert_eq!(files[0].kind, TargetKind::GameFile);
        assert_eq!(info.forced, vec!["Organized Stalker Data/README.txt".to_string()]);
        assert!(info.unmapped.is_empty());

        // A selected file with an empty target derives its path from the selected folder.
        {
            let entry = db.find_mod_mut("m").unwrap();
            entry.forced_files.insert("Organized Stalker Data/README.txt".into(), String::new());
            entry.forced_dirs.insert("Organized Stalker Data".into(), "Stalker2/Content/CustomSongs".into());
        }
        let (files, info) = plan_mod(&db, &game(), &mods, "m", 1);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].target, "Stalker2/Content/CustomSongs/README.txt");
        assert_eq!(info.forced_dirs, vec!["Organized Stalker Data".to_string()]);
        // The tree preview derives the same target even before the file is selected.
        assert_eq!(
            derived_forced_file_target(db.find_mod("m").unwrap(), "Organized Stalker Data/README.txt"),
            "Stalker2/Content/CustomSongs/README.txt"
        );

        // A selected folder is planned even when no files inside are selected.
        db.find_mod_mut("m").unwrap().forced_files.clear();
        let (files, dirs, info) = plan_mod_full(&db, &game(), &mods, "m", 1, false);
        assert!(files.is_empty());
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].target, "Stalker2/Content/CustomSongs");
        assert_eq!(info.forced_dirs, vec!["Organized Stalker Data".to_string()]);

        db.find_mod_mut("m").unwrap().forced_dirs.clear();
        let (files, info) = plan_mod(&db, &game(), &mods, "m", 1);
        assert!(files.is_empty());
        assert_eq!(info.unmapped, vec!["Organized Stalker Data/README.txt".to_string()]);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn root_meta_ini_never_enters_plan_but_nested_meta_ini_does() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-root-meta-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mods = root.join("mods");
        let mod_dir = mods.join("m");
        std::fs::create_dir_all(mod_dir.join("Sub")).unwrap();
        std::fs::write(mod_dir.join("meta.ini"), "[General]\r\nnotes=x\r\n").unwrap();
        std::fs::write(mod_dir.join("Sub/meta.ini"), "nested=1\r\n").unwrap();
        std::fs::write(mod_dir.join("Loose.txt"), "text").unwrap();
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "m",
            "name": "m",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [{ "src": "", "dest": "", "priority": 0 }],
                "groups": []
            }
        }))
        .unwrap();
        let mut db = Db::default();
        db.mods.push(entry);
        let (planned, info) = plan_mod_with(&db, &game(), &mods, "m", 1, true);
        assert!(
            !planned.iter().any(|f| f.logical.eq_ignore_ascii_case("meta.ini")),
            "{:?}",
            planned.iter().map(|f| &f.logical).collect::<Vec<_>>()
        );
        assert!(
            info.unmapped.iter().any(|u| u == "Sub/meta.ini"),
            "nested meta.ini must remain ordinary content: {:?}",
            info.unmapped
        );
        assert!(!info.unmapped.iter().any(|u| u.eq_ignore_ascii_case("meta.ini")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separators_are_skipped_and_priority_is_dense_over_mods_only() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-plan-separator-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mods = root.join("mods");
        for id in ["a", "b", "c", "d"] {
            let dir = mods.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let file = format!("{}_P.pak", id.to_uppercase());
            std::fs::write(dir.join(&file), b"pak").unwrap();
        }
        let mut db = Db::default();
        db.settings.preserve_structure = false;
        db.settings.add_p_suffix = false;
        for id in ["a", "b", "c", "d"] {
            let entry: ModEntry = serde_json::from_value(serde_json::json!({
                "id": id,
                "name": id,
                "installedAt": 0,
                "updatedAt": 0,
                "layout": {
                    "root": "",
                    "fomod": false,
                    "base": [{ "src": format!("{}_P.pak", id.to_uppercase()), "dest": format!("{}_P.pak", id.to_uppercase()), "priority": 0 }],
                    "groups": []
                }
            }))
            .unwrap();
            db.mods.push(entry);
        }
        let profile = ProfileData {
            entries: vec![
                ProfileEntry::Mod { id: "a".into(), enabled: true },
                ProfileEntry::Separator { id: "Group_separator".into() },
                ProfileEntry::Mod { id: "b".into(), enabled: true },
                ProfileEntry::Mod { id: "c".into(), enabled: false },
                ProfileEntry::Mod { id: "d".into(), enabled: true },
            ],
            ..Default::default()
        };
        let plan = build(&db, &profile, &game(), &mods);
        assert!(!plan.per_mod.contains_key("Group_separator"));
        let targets: BTreeMap<&str, &str> = plan
            .files
            .iter()
            .map(|f| (f.mod_id.as_str(), f.target.as_str()))
            .collect();
        assert!(targets["a"].contains("001_a_A_P.pak"), "{}", targets["a"]);
        assert!(targets["b"].contains("002_b_B_P.pak"), "{}", targets["b"]);
        assert!(targets["d"].contains("004_d_D_P.pak"), "{}", targets["d"]);
        assert!(!targets.contains_key("c"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn separator_insert_and_move_does_not_change_mod_priorities_or_fixed_targets() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-plan-separator-move-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mods = root.join("mods");
        for id in ["a", "b", "c", "patch"] {
            let dir = mods.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            let file = if id == "patch" {
                "P.pak".to_string()
            } else {
                format!("{}_P.pak", id.to_uppercase())
            };
            std::fs::write(dir.join(&file), b"pak").unwrap();
        }
        let mut db = Db::default();
        db.settings.preserve_structure = false;
        db.settings.add_p_suffix = false;
        for id in ["a", "b", "c"] {
            let entry: ModEntry = serde_json::from_value(serde_json::json!({
                "id": id,
                "name": id,
                "installedAt": 0,
                "updatedAt": 0,
                "layout": {
                    "root": "",
                    "fomod": false,
                    "base": [{ "src": format!("{}_P.pak", id.to_uppercase()), "dest": format!("{}_P.pak", id.to_uppercase()), "priority": 0 }],
                    "groups": []
                }
            }))
            .unwrap();
            db.mods.push(entry);
        }
        let mut patch: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "patch",
            "name": "patch",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [{ "src": "P.pak", "dest": "P.pak", "priority": 0 }],
                "groups": []
            }
        }))
        .unwrap();
        patch.fixed_targets.insert(
            "P.pak".into(),
            "Stalker2/Content/Paks/~mods/Fixed/P.pak".into(),
        );
        db.mods.push(patch);

        let mod_entries = vec![
            ProfileEntry::Mod {
                id: "a".into(),
                enabled: true,
            },
            ProfileEntry::Mod {
                id: "b".into(),
                enabled: true,
            },
            ProfileEntry::Mod {
                id: "c".into(),
                enabled: true,
            },
            ProfileEntry::Mod {
                id: "patch".into(),
                enabled: true,
            },
        ];
        let snapshot = |entries: &[ProfileEntry]| {
            let profile = ProfileData {
                entries: entries.to_vec(),
                ..Default::default()
            };
            let plan = build(&db, &profile, &game(), &mods);
            let targets: BTreeMap<String, String> = plan
                .files
                .iter()
                .map(|f| (format!("{}:{}", f.mod_id, f.logical), f.target.clone()))
                .collect();
            let info: BTreeMap<String, (usize, usize, bool)> = plan
                .per_mod
                .iter()
                .map(|(id, info)| {
                    (
                        id.clone(),
                        (info.files, info.covered, info.fully_overwritten),
                    )
                })
                .collect();
            (targets, info)
        };

        let baseline = snapshot(&mod_entries);
        let mut inserted = vec![
            ProfileEntry::Separator {
                id: "First_separator".into(),
            },
            mod_entries[0].clone(),
            ProfileEntry::Separator {
                id: "Group_separator".into(),
            },
        ];
        inserted.extend(mod_entries[1..].iter().cloned());
        let moved = vec![
            mod_entries[0].clone(),
            mod_entries[1].clone(),
            ProfileEntry::Separator {
                id: "Group_separator".into(),
            },
            mod_entries[2].clone(),
            ProfileEntry::Separator {
                id: "First_separator".into(),
            },
            mod_entries[3].clone(),
        ];
        assert_eq!(snapshot(&inserted), baseline);
        assert_eq!(snapshot(&moved), baseline);
        assert_eq!(
            baseline.0.get("a:A_P.pak").map(String::as_str),
            Some("Stalker2/Content/Paks/~mods/001_a_A_P.pak")
        );
        assert_eq!(
            baseline.0.get("patch:P.pak").map(String::as_str),
            Some("Stalker2/Content/Paks/~mods/Fixed/P.pak")
        );
        assert!(!baseline.0.keys().any(|key| key.contains("_separator")));
        assert!(!baseline.1.contains_key("Group_separator"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn root_layout_skips_root_meta_ini_but_keeps_nested_meta_ini() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-root-layout-meta-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let mods = root.join("mods");
        let mod_dir = mods.join("m");
        std::fs::create_dir_all(mod_dir.join("Stalker2/Content/Paks")).unwrap();
        std::fs::create_dir_all(mod_dir.join("Sub")).unwrap();
        std::fs::write(mod_dir.join("meta.ini"), "[General]\r\nversion=1\r\n").unwrap();
        std::fs::write(mod_dir.join("Sub/meta.ini"), "nested=1\r\n").unwrap();
        std::fs::write(mod_dir.join("Stalker2/Content/Paks/Mod_P.pak"), b"pak").unwrap();
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "m",
            "name": "m",
            "installedAt": 0,
            "updatedAt": 0,
            "rootLayout": true,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap();
        let mut db = Db::default();
        db.mods.push(entry);
        let (planned, info) = plan_mod_with(&db, &game(), &mods, "m", 1, true);
        assert!(
            !planned.iter().any(|f| f.logical.eq_ignore_ascii_case("meta.ini")),
            "{:?}",
            planned.iter().map(|f| &f.logical).collect::<Vec<_>>()
        );
        assert!(
            !info
                .unmapped
                .iter()
                .any(|logical| logical.eq_ignore_ascii_case("meta.ini")),
            "{:?}",
            info.unmapped
        );
        assert!(
            info.unmapped.iter().any(|logical| logical == "Sub/meta.ini"),
            "{:?}",
            info.unmapped
        );
        std::fs::remove_dir_all(root).unwrap();
    }

}
