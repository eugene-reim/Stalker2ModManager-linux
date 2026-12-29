mod archive;
#[cfg(test)]
mod e2e_tests;
mod fomod;
mod game;
mod gvas;
mod i18n;
mod install;
mod keybinds;
mod launcher;
mod layout;
mod lutris;
mod mangohud;
mod model;
// Storage format primitives shared by profiles, library, migration and separators.
#[allow(dead_code)]
mod storage_format;
mod nexus;
pub mod vfs;
mod pak;
mod persistence;
mod plan;
mod profiles;
mod library;
pub mod roots;
// Per-run staging state for VFS launches.
pub mod staging;
#[doc(hidden)]
pub use staging::scope::{exec_payload, PAYLOAD_ARG};
mod tools;
mod tweaks;
mod util;

use anyhow::{anyhow, bail, Context, Result};
use game::{DetectedInstall, GameInfo};
use install::InstallMeta;
use model::{Db, ModEntry, NexusRef, Platform, Settings, SteamSetupSuggestion, Tool, UpdateInfo};
use profiles::{ProfileData, ProfileEntry};
use nexus::NexusUser;
use plan::{ConflictReport, ModConflicts, ModPlanInfo, PakCache};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use util::{now, read_json, write_json};

type Res<T> = std::result::Result<T, String>;

pub struct Paths {
    pub data: PathBuf,
    pub mods: PathBuf,
    pub downloads: PathBuf,
    pub overwrite: PathBuf,
    pub state: PathBuf,
}

impl Paths {
    fn new(data: PathBuf) -> Self {
        Paths {
            mods: data.join("mods"),
            downloads: data.join("downloads"),
            overwrite: data.join("overwrite"),
            state: data.join("state.json"),
            data,
        }
    }
}

pub struct Core {
    paths: Arc<Paths>,
    db: Db,
    profile: ProfileData,
    cache: PakCache,
    nexus_user: Option<NexusUser>,
    recovery_warnings: Vec<String>,
    downloads: Arc<Mutex<Vec<Download>>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    id: String,
    file_name: String,
    mod_id: u64,
    file_id: u64,
    mod_name: Option<String>,
    version: Option<String>,
    received: u64,
    total: Option<u64>,
    /// running | done | failed | installed
    state: String,
    error: Option<String>,
    path: String,
    started_at: u64,
    #[serde(default)]
    meta: Option<InstallMetaSer>,
    #[serde(default)]
    replace: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct InstallMetaSer {
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    summary: Option<String>,
    picture_url: Option<String>,
    nexus: Option<NexusRef>,
}

impl From<InstallMetaSer> for InstallMeta {
    fn from(m: InstallMetaSer) -> Self {
        InstallMeta { name: m.name, version: m.version, author: m.author, summary: m.summary, picture_url: m.picture_url, nexus: m.nexus }
    }
}

#[derive(Clone)]
pub struct AppCore {
    core: Arc<Mutex<Core>>,
    paths: Arc<Paths>,
    downloads: Arc<Mutex<Vec<Download>>>,
    /// One background waiter at a time for a staged game/tool run.
    staging_watch: Arc<AtomicBool>,
    /// Only the watcher owns the launcher; Stop can borrow the current one.
    staging_process: Arc<Mutex<Weak<WatchedProcess>>>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct ToolMod {
    mod_id: Option<String>,
    enabled: bool,
    version: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct ToolsView {
    mcm: ToolMod,
}

impl AppCore {
    fn lock(&self) -> MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Core {
    fn save(&self) -> Result<()> {
        persistence::save(&self.paths.data, &self.db)
    }
    fn profiles_root(&self) -> PathBuf {
        profiles::profiles_root(&self.paths.data)
    }
    fn known_folders(&self) -> BTreeSet<String> {
        let mut names = library::existing_directory_names(&self.mods_dir());
        names.retain(|name| {
            storage_format::is_modlist_name_valid(name) && !name.to_ascii_lowercase().starts_with(".s2mm-")
        });
        for entry in &self.db.mods {
            names.insert(entry.id.clone());
        }
        names
    }
    fn load_active_profile(&mut self) -> Result<()> {
        let root = self.profiles_root();
        let name = self.db.active_profile.clone();
        let known = self.known_folders();
        self.profile = profiles::load_profile(&root, &name, &known)?;
        Ok(())
    }
    fn save_active_profile(&self) -> Result<()> {
        profiles::save_profile(&self.profiles_root(), &self.db.active_profile, &self.profile)
    }
    /// Configured mod library, or the default `<data>/mods`.
    fn mods_dir(&self) -> PathBuf {
        self.db
            .settings
            .library_dir
            .as_ref()
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.mods.clone())
    }

    fn overwrite_dir(&self) -> PathBuf {
        self.paths.overwrite.clone()
    }

    fn overwrite_files(&self) -> Vec<String> {
        let root = self.overwrite_dir();
        if !root.is_dir() {
            return Vec::new();
        }
        let mut out: Vec<String> = walkdir::WalkDir::new(&root)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| {
                let rel = crate::util::rel_path(&root, e.path()).replace('\\', "/");
                // VFS bookkeeping is not user-visible Overwrite content.
                if rel
                    .split('/')
                    .any(|part| part.to_ascii_lowercase().starts_with(".s2mm-"))
                {
                    return None;
                }
                if let Ok(logical) = crate::roots::root_path_to_virtual(&rel) {
                    return Some(logical);
                }
                // Keep recognized root entries visible even when a deeper
                // component is invalid, so create-mod/sync can report it.
                let (root, rest) = rel.split_once('/').unwrap_or((rel.as_str(), ""));
                if rest.is_empty() {
                    return None;
                }
                crate::roots::ROOT_TABLE.iter().find_map(|(name, prefix)| {
                    if !name.eq_ignore_ascii_case(root) {
                        return None;
                    }
                    Some(if prefix.is_empty() {
                        rest.to_string()
                    } else {
                        format!("{prefix}/{rest}")
                    })
                })
            })
            .collect();
        out.sort();
        out
    }

    fn clear_overwrite(&self) -> Result<()> {
        let root = self.overwrite_dir();
        if !root.is_dir() {
            return Ok(());
        }
        for entry in std::fs::read_dir(&root)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with(".s2mm-") && name != ".s2mm-whiteout" {
                continue;
            }
            if path.is_dir() {
                std::fs::remove_dir_all(&path)?;
            } else {
                std::fs::remove_file(&path)?;
            }
        }
        Ok(())
    }

    fn game(&self) -> Option<GameInfo> {
        let path = self.db.settings.game_path.as_ref()?;
        let root = Path::new(path);
        game::remember_location(root, &self.db.settings);
        Some(game::inspect(root, &self.db.settings))
    }

    fn require_game(&self) -> Result<GameInfo> {
        let g = self.game().ok_or_else(|| anyhow!(tr!("No game folder set", "Папка игры не задана")))?;
        if !g.valid {
            bail!(tr!("The folder {} does not contain Stalker 2", "В папке {} нет Stalker 2", g.path));
        }
        Ok(g)
    }

    fn state_view(&mut self) -> StateView {
        let game = self.game();
        let library = self.mods_dir();
        let mut per_mod: BTreeMap<String, ModPlanInfo> = BTreeMap::new();
        let mut conflicts = ConflictReport::default();
        let mut unmanaged = Vec::new();
        let mut dll_conflicts: Vec<DllConflict> = Vec::new();
        let mut asi_loader = None;
        let mut asi_plugins = 0;
        if let Some(g) = game.as_ref().filter(|g| g.valid) {
            let plan = plan::build_with_overwrite(
                &self.db,
                &self.profile,
                g,
                &library,
                Some(&self.paths.overwrite),
            );
            asi_loader = plan::find_asi_loader(g, &plan);
            asi_plugins = plan.files.iter().filter(|file| crate::util::ext_lower(&file.target) == "asi").count();
            conflicts = plan::conflicts(&plan, &mut self.cache);
            per_mod = plan.per_mod.into_iter().collect();
            unmanaged = unmanaged_files(g);
            let prefix = format!("{}/", g.binaries_dir);
            dll_conflicts = plan
                .overrides
                .iter()
                .filter_map(|(target, loser, winner)| {
                    let rest = target.strip_prefix(&prefix)?;
                    if rest.contains('/') || !rest.to_lowercase().ends_with(".dll") {
                        return None;
                    }
                    Some(DllConflict { file: target.clone(), winner: winner.clone(), loser: loser.clone() })
                })
                .collect();
        }
        let mut priority = 0usize;
        let mut mods = Vec::new();
        let mut entries = Vec::new();
        for profile_entry in &self.profile.entries {
            match profile_entry {
                ProfileEntry::Mod { id, enabled } => {
                    let Some(mod_entry) = self.db.find_mod(id).cloned() else {
                        continue;
                    };
                    priority += 1;
                    mods.push(ModView {
                        plan: per_mod.get(id).cloned().unwrap_or_default(),
                        conflicts: conflicts.per_mod.get(id).cloned().unwrap_or_default(),
                        enabled: *enabled,
                        priority,
                        entry: mod_entry,
                    });
                    entries.push(ListEntry::Mod {
                        id: id.clone(),
                        priority,
                    });
                }
                ProfileEntry::Separator { id } => {
                    priority += 1;
                    let name = storage_format::separator_display_name(id).to_string();
                    let color = library::separator_color(&library, id).map(storage_format::argb_to_hex_color);
                    let collapsed = self.profile.collapsed.contains(&name);
                    entries.push(ListEntry::Separator {
                        id: id.clone(),
                        name,
                        color,
                        collapsed,
                        priority,
                    });
                }
            }
        }
        let launch_issue = game.as_ref().filter(|game| game.valid).and_then(|game| {
            launcher::target(game, &self.db.settings).err().map(|error| error.to_string())
        });
        StateView {
            detected: if game.as_ref().is_some_and(|game| game.valid) {
                Vec::new()
            } else {
                game::detect_installs()
            },
            settings: self.db.settings.clone(),
            game,
            mods,
            entries,
            profiles: profiles::scan_profiles(&self.profiles_root())
                .into_iter()
                .map(|name| ProfileInfo {
                    id: name.clone(),
                    name,
                })
                .collect(),
            active_profile: self.db.active_profile.clone(),
            unmanaged,
            overwrite: self.overwrite_files(),
            nexus_user: self.nexus_user.clone(),
            nexus_enabled: nexus::ENABLED,
            data_dir: self.paths.data.to_string_lossy().into_owned(),
            library_dir: library.to_string_lossy().into_owned(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            // Linux is the only supported platform; the field stays in the
            // frontend state contract.
            is_linux: true,
            dll_conflicts,
            external_tools: self.db.tools.clone(),
            conflict_errors: conflicts.errors.len(),
            tools: self.tools(),
            run: self.run_view(),
            launch_issue,
            asi_loader,
            asi_plugins,
            recovery_warnings: self.recovery_warnings.clone(),
        }
    }

    fn run_view(&self) -> staging::state::RunView {
        let staging = staging::state::Staging::new(&self.paths.data, &self.paths.overwrite);
        let state = staging.status().ok().and_then(|status| status.run);
        let game_running = game::is_running();
        let process_group_alive = state
            .as_ref()
            .map(|run| staging.session_running(run).unwrap_or(true))
            .unwrap_or(false);
        staging::state::classify_run(state.as_ref(), game_running, process_group_alive)
    }

    fn tool_mod(&self, id: Option<&String>, name_hint: &str) -> ToolMod {
        let entry = id
            .and_then(|id| self.db.find_mod(id))
            .or_else(|| self.db.mods.iter().find(|m| m.name.to_lowercase().contains(name_hint)));
        match entry {
            Some(e) => ToolMod {
                mod_id: Some(e.id.clone()),
                enabled: self.profile.entries.iter().any(|entry| {
                    matches!(entry, ProfileEntry::Mod { id, enabled } if id == &e.id && *enabled)
                }),
                version: e.version.clone(),
            },
            None => ToolMod { mod_id: None, enabled: false, version: None },
        }
    }

    fn tools(&self) -> ToolsView {
        ToolsView { mcm: self.tool_mod(None, "mod configuration menu") }
    }

    fn insert_mod(&mut self, entry: ModEntry, enable: bool) -> Result<()> {
        let id = entry.id.clone();
        if let Some(existing) = self.db.find_mod_mut(&id) {
            *existing = entry;
            return Ok(());
        }
        self.db.mods.push(entry);
        let root = self.profiles_root();
        let mut names = profiles::scan_profiles(&root);
        if names.is_empty() {
            std::fs::create_dir_all(&root)?;
            profiles::save_profile(&root, &self.db.active_profile, &self.profile)?;
            names = profiles::scan_profiles(&root);
        }
        let known = self.known_folders();
        let active = self.db.active_profile.clone();
        for name in &names {
            let mut data = profiles::load_profile(&root, name, &known)?;
            if name == &active {
                if enable {
                    for profile_entry in &mut data.entries {
                        if let ProfileEntry::Mod { id: entry_id, enabled } = profile_entry {
                            if entry_id == &id {
                                *enabled = true;
                            }
                        }
                    }
                    profiles::save_profile(&root, name, &data)?;
                }
                self.profile = data;
            }
        }
        Ok(())
    }
}

/// Physical files under `<game>/~mods`. VFS never populates this folder, so any
/// file found here belongs to manual installation or an older setup and can be
/// imported into S2MM.
fn unmanaged_files(game: &GameInfo) -> Vec<String> {
    let dir = game.abs(&game.mods_dir);
    let mut out: Vec<String> = walkdir::WalkDir::new(&dir)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| format!("{}/{}", game.mods_dir, crate::util::rel_path(&dir, entry.path())))
        .collect();
    out.sort();
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModView {
    #[serde(flatten)]
    entry: ModEntry,
    enabled: bool,
    priority: usize,
    plan: ModPlanInfo,
    conflicts: ModConflicts,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileInfo {
    id: String,
    name: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ListEntry {
    Mod {
        id: String,
        priority: usize,
    },
    Separator {
        id: String,
        name: String,
        color: Option<String>,
        collapsed: bool,
        priority: usize,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateView {
    settings: Settings,
    game: Option<GameInfo>,
    detected: Vec<DetectedInstall>,
    mods: Vec<ModView>,
    entries: Vec<ListEntry>,
    profiles: Vec<ProfileInfo>,
    active_profile: String,
    unmanaged: Vec<String>,
    /// Files captured in the Overwrite layer, relative to `<data>/overwrite`.
    overwrite: Vec<String>,
    nexus_user: Option<NexusUser>,
    nexus_enabled: bool,
    data_dir: String,
    library_dir: String,
    app_version: String,
    /// Lutris launching and the Lutris option in Settings are Linux-only.
    is_linux: bool,
    /// Same-name DLLs in the game's binaries folder; later mods win.
    dll_conflicts: Vec<DllConflict>,
    /// External executables launched in the game's Wine prefix.
    external_tools: Vec<Tool>,
    conflict_errors: usize,
    tools: ToolsView,
    run: staging::state::RunView,
    launch_issue: Option<String>,
    asi_loader: Option<String>,
    asi_plugins: usize,
    recovery_warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct DllConflict {
    file: String,
    winner: String,
    loser: String,
}

async fn with_core<T: Send + 'static>(app: &AppCore, f: impl FnOnce(&mut Core) -> Result<T> + Send + 'static) -> Res<T> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut core = app.lock();
        f(&mut core).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn notice(app: &AppHandle, kind: &str, message: impl Into<String>) {
    let _ = app.emit("notice", serde_json::json!({ "kind": kind, "message": message.into() }));
}

fn emit_downloads(app: &AppHandle, core: &AppCore) {
    let list = core.downloads.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let _ = app.emit("downloads-changed", list);
}

/// Asks the frontend to open the FOMOD/option dialog for a freshly installed mod.
fn emit_needs_setup(app: &AppHandle, entry: &ModEntry) {
    if entry.needs_setup {
        let _ = app.emit("mod-needs-setup", entry.id.clone());
    }
}

fn downloads_path(core: &AppCore) -> PathBuf {
    core.paths.data.join("downloads.json")
}

/// Mark interrupted downloads as failed and keep the rest in newest-first order.
fn normalize_downloads(list: &mut Vec<Download>) {
    let mut seen = std::collections::HashSet::new();
    list.retain(|d| seen.insert(d.id.clone()));
    for d in list.iter_mut() {
        if d.state == "running" {
            d.state = "failed".into();
            d.error = Some(tr!(
                "Download interrupted by an app restart",
                "Загрузка прервана перезапуском приложения"
            ));
        }
        if matches!(d.state.as_str(), "done" | "failed") && !Path::new(&d.path).is_file() {
            d.state = "failed".into();
            d.error = Some(tr!(
                "File is no longer present",
                "Файл больше не существует"
            ));
            d.received = 0;
        }
    }
    list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
}

/// Rebuild history from archives that are still in the downloads folder. Used on
/// the first start after persistence was introduced, and when downloads.json is damaged.
fn recover_downloads(folder: &Path) -> Vec<Download> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !archive::is_supported(&path) {
            continue;
        }
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if file_name.is_empty() {
            continue;
        }
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| file_name.clone());
        let (mod_id, mod_name, version) = match install::parse_nexus_filename(&stem) {
            Some((name, id, version)) => (id, Some(name), version),
            None => (0, Some(stem), None),
        };
        let metadata = entry.metadata().ok();
        let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let started_at = metadata
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or_else(now);
        list.push(Download {
            id: uuid::Uuid::new_v4().simple().to_string(),
            file_name,
            mod_id,
            file_id: 0,
            mod_name,
            version,
            received: size,
            total: Some(size),
            state: "done".into(),
            error: None,
            path: path.to_string_lossy().into_owned(),
            started_at,
            meta: None,
            replace: None,
        });
    }
    list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    list
}

fn load_downloads(data: &Path, folder: &Path) -> (Vec<Download>, Option<String>) {
    let path = data.join("downloads.json");
    if path.is_file() {
        match read_json::<Vec<Download>>(&path) {
            Ok(mut list) => {
                normalize_downloads(&mut list);
                (list, None)
            }
            Err(e) => {
                let mut list = recover_downloads(folder);
                normalize_downloads(&mut list);
                (list, Some(format!("downloads.json: {e:#}")))
            }
        }
    } else {
        let mut list = recover_downloads(folder);
        normalize_downloads(&mut list);
        (list, None)
    }
}

/// Mark downloaded entries as installed when they match a mod that is already in
/// the library. Recovered entries have no Nexus metadata, so the archive name is
/// the reliable link; a Nexus file id is used when it is available.
fn reconcile_downloads(list: &mut [Download], mods: &[ModEntry]) {
    for d in list.iter_mut().filter(|d| d.state == "done") {
        let Some(m) = mods.iter().find(|m| {
            let archive_match = m
                .archive_name
                .as_deref()
                .is_some_and(|archive| archive.eq_ignore_ascii_case(&d.file_name));
            let file_match = d.file_id != 0
                && m.nexus.as_ref().is_some_and(|nexus| {
                    nexus.file_id == Some(d.file_id) && (d.mod_id == 0 || nexus.mod_id == d.mod_id)
                });
            archive_match || file_match
        }) else {
            continue;
        };
        d.state = "installed".into();
        d.error = None;
        d.mod_name = Some(m.name.clone());
        d.version = m.version.clone();
        if let Some(nexus) = &m.nexus {
            d.mod_id = nexus.mod_id;
            if let Some(file_id) = nexus.file_id {
                d.file_id = file_id;
            }
        }
        if d.meta.is_none() {
            d.meta = Some(InstallMetaSer {
                name: Some(m.name.clone()),
                version: m.version.clone(),
                author: m.author.clone(),
                summary: m.summary.clone(),
                picture_url: m.picture_url.clone(),
                nexus: m.nexus.clone(),
            });
        }
    }
}

fn save_downloads(core: &AppCore) {
    let list = core.downloads.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if let Err(e) = write_json(&downloads_path(core), &list) {
        if let Ok(mut c) = core.core.try_lock() {
            c.recovery_warnings.push(tr!(
                "Could not save download history: {e:#}",
                "Не удалось сохранить историю загрузок: {e:#}",
                e = e
            ));
        } else {
            eprintln!("downloads.json: {e:#}");
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum NxmStartup {
    Register,
    Unregister,
    Ignore,
}

fn nxm_startup_action(enabled: bool, handler: bool) -> NxmStartup {
    match (enabled, handler) {
        (true, true) => NxmStartup::Register,
        (false, true) => NxmStartup::Unregister,
        _ => NxmStartup::Ignore,
    }
}

// ---------------------------------------------------------------- state & game

#[tauri::command]
async fn get_state(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, |c| Ok(c.state_view())).await
}

#[tauri::command]
async fn detect_games() -> Res<Vec<DetectedInstall>> {
    tauri::async_runtime::spawn_blocking(game::detect_installs).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn detect_lutris_games(path: Option<String>) -> Res<lutris::LutrisDiscovery> {
    tauri::async_runtime::spawn_blocking(move || lutris::discover(path.as_deref().map(Path::new)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn detect_proton_runners() -> Res<Vec<String>> {
    tauri::async_runtime::spawn_blocking(launcher::installed_proton)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn mangohud_installed() -> bool {
    mangohud::installed()
}

fn installed_proton_paths() -> Vec<PathBuf> {
    launcher::installed_proton()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

#[tauri::command]
async fn suggest_steam_setup(path: String) -> Res<SteamSetupSuggestion> {
    tauri::async_runtime::spawn_blocking(move || {
        let profile = launcher::build_steam_profile(Path::new(&path), &installed_proton_paths())?;
        Ok(SteamSetupSuggestion {
            exe: profile.exe,
            prefix: profile.prefix,
            runner: profile.runner,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn setup_steam_profile(core: State<'_, AppCore>, path: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let previous = c.db.settings.clone();
        launcher::setup_steam_install(&mut c.db, Path::new(&path), &installed_proton_paths())
            .map_err(anyhow::Error::msg)?;
        if let Err(error) = c.save() {
            c.db.settings = previous;
            return Err(error);
        }
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn import_launch_profile(core: State<'_, AppCore>, id: u64) -> Res<StateView> {
    with_core(&core, move |c| {
        let game = c.require_game()?;
        let profile = lutris::import_profile(id, now())?;
        launcher::validate_profile(&profile, &game)?;
        c.db.settings.game_profile = Some(profile);
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn save_launch_profile(core: State<'_, AppCore>, exe: String, prefix: String, runner: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let game = c.require_game()?;
        let mut profile = c.db.settings.game_profile.clone()
            .filter(|profile| profile.root == game.path && profile.prefix == prefix)
            .unwrap_or_default();
        profile.root = game.path.clone();
        profile.exe = exe;
        profile.prefix = prefix;
        profile.runner = runner;
        launcher::validate_profile(&profile, &game)?;
        if !Path::new(&profile.runner).is_absolute() || !lutris::proton_script_ready(Path::new(&profile.runner)) {
            bail!(tr!(
                "Select a folder containing an executable Proton script.",
                "Выберите папку с исполняемым скриптом Proton."
            ));
        }
        c.db.settings.game_profile = Some(profile);
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn set_game_path(core: State<'_, AppCore>, path: String, platform: Option<Platform>) -> Res<StateView> {
    with_core(&core, move |c| {
        let root = game::normalize_root(Path::new(&path))
            .ok_or_else(|| anyhow!(tr!("No Stalker 2 found in {path} (expected a folder containing “Stalker2\\Content\\Paks”).", "В {path} не найден Stalker 2 (ожидается папка с «Stalker2\\Content\\Paks»).", path = path)))?;
        c.db.settings.game_path = Some(root.to_string_lossy().into_owned());
        c.db.settings.platform = platform.unwrap_or_else(|| game::guess_platform(&root));
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn save_settings(app: AppHandle, core: State<'_, AppCore>, settings: Settings) -> Res<StateView> {
    let _ = app;
    with_core(&core, move |c| {
        let mut settings = settings;
        // The library is moved by `set_mod_library`, never by a generic settings save.
        settings.library_dir = c.db.settings.library_dir.clone();
        // Launch profiles have their own validated setup and import commands.
        settings.game_profile = c.db.settings.game_profile.clone();
        // Keep the stored language inside the supported set so the selector and
        // the backend cannot disagree for the rest of the session.
        settings.language = crate::persistence::normalize_language_value(&settings.language);
        if settings.nxm_handler != c.db.settings.nxm_handler {
            let prev = nexus::set_protocol_handler(settings.nxm_handler, c.db.settings.nxm_previous.as_deref())?;
            settings.nxm_previous = if settings.nxm_handler { prev.or(c.db.settings.nxm_previous.clone()) } else { None };
        } else {
            settings.nxm_previous = c.db.settings.nxm_previous.clone();
        }
        if settings.nexus_api_key != c.db.settings.nexus_api_key {
            c.nexus_user = None;
        }
        c.db.settings = settings;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn run_game(app: AppHandle, core: State<'_, AppCore>) -> Res<StateView> {
    let app_core = core.inner().clone();
    with_core(&core, move |c| {
        let g = c.require_game()?;
        let plan = plan::build_with_overwrite(&c.db, &c.profile, &g, &c.mods_dir(), Some(&c.paths.overwrite));
        let spec = game_launch_spec(c, &g, &plan)?;
        mangohud::write_config_if_enabled(&c.paths.data, &c.db.settings.mangohud)?;
        game::require_scope_manager()?;
        let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
        let operation = staging.lock_operation()?;
        staging.ensure_run_stopped()?;
        if !staging::launch::try_begin_run(&app_core.staging_watch) {
            bail!(tr!(
                "An S2MM-owned process is already running. Stop it first.",
                "Уже запущен процесс S2MM. Сначала остановите его."
            ));
        }
        let result = (|| -> Result<StateView> {
            vfs::shim::ensure_shim(&c.paths.data)?;
            begin_vfs_run(c, &g, &staging)?;
            let watched = std::fs::File::open(&staging.paths.lock)?;
            let child = spawn_staged_game(&g, &staging, &spec)?;
            drop(operation);
            let state = c.state_view();
            spawn_process_watcher(app.clone(), app_core.clone(), g.root(), staging, watched, child);
            Ok(state)
        })();
        if result.is_err() {
            staging::launch::end_run(&app_core.staging_watch);
        }
        result
    })
    .await
}

fn spawn_staged_game(
    game: &GameInfo,
    staging: &staging::state::Staging,
    spec: &launcher::LaunchSpec,
) -> Result<std::process::Child> {
    let result = (|| -> Result<_> {
        let kind = staging::state::RunKind::Game;
        staging.spawn_session(spec.command(), kind, None, None)
    })();
    if result.is_err() {
        let _ = staging.finish_run_locked(&game.root());
    }
    result
}

fn game_launch_spec(c: &Core, game: &GameInfo, plan: &plan::Plan) -> Result<launcher::LaunchSpec> {
    let settings = &c.db.settings;
    let launcher::Target::Proton { profile, umu } = launcher::target(game, settings)?;
    let merged = staging::farm::layers_root(&c.paths.data).join("merged");
    let vfs_paths = launcher::VfsPaths {
        data: &c.paths.data,
        upper: &c.paths.overwrite,
        layer: &merged,
    };
    let spec = launcher::launch_spec(
        &umu,
        profile,
        game.platform,
        &settings.launch_args,
        desired_dll_overrides(game, plan),
        vfs_paths,
        Some((&settings.mangohud, &c.paths.data)),
    )?;
    Ok(spec)
}

/// Builds the session (layers, Overwrite as upper) and a fresh per-run work
/// directory. The real game folder is never modified.
fn new_vfs_session(
    c: &Core,
    game: &GameInfo,
    plan: &plan::Plan,
    layers: &[staging::farm::LayerInfo],
    tag: &str,
) -> Result<vfs::session::VfsSession> {
    let work = staging::farm::make_work(&c.paths.data, tag)?;
    Ok(vfs::session::VfsSession {
        game: game.path.clone(),
        upper: c.paths.overwrite.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: layers.iter().map(|layer| layer.dir.to_string_lossy().into_owned()).collect(),
        started_at: now(),
        origins: vfs::session::origins_from_plan(plan),
        upper_before: vfs::session::upper_files(&c.paths.overwrite),
    })
}

/// Prepares the farm, session and run lock for a VFS run. The real game folder
/// is never modified.
fn begin_vfs_run(
    c: &mut Core,
    game: &GameInfo,
    staging: &staging::state::Staging,
) -> Result<()> {
    staging.recover_pending_locked()?;
    staging.begin_vfs(Path::new(&game.path))?;
    let attempt = (|| -> Result<()> {
        std::fs::create_dir_all(&c.paths.overwrite)?;
        let plan = plan::build_with_overwrite(&c.db, &c.profile, game, &c.mods_dir(), Some(&c.paths.overwrite));
        let layers = staging::farm::build_layers(
            &staging::farm::specs_from_plan(&plan, &c.profile),
            &staging::farm::layers_root(&c.paths.data),
        )?;
        staging::farm::reap_work(&c.paths.data, None);
        let session = new_vfs_session(c, game, &plan, &layers, "run")?;
        if let Err(error) = session.save(&c.paths.data) {
            let _ = staging::farm::remove_work(Path::new(&session.work));
            return Err(error);
        }
        Ok(())
    })();
    if attempt.is_err() {
        let _ = staging.finish_run_locked(Path::new(&game.path));
    }
    attempt
}

fn record_tool_vfs_session(
    game: &GameInfo,
    staging: &staging::state::Staging,
    tool: &Tool,
) -> Result<()> {
    if let Err(error) = staging.record_session(
        staging::state::RunKind::Tool,
        Some(tool.id.clone()),
        Some(tool.name.clone()),
        None,
    ) {
        return Err(finish_failed_vfs_run(game, staging, error));
    }
    Ok(())
}

fn begin_tool_vfs_run(
    c: &mut Core,
    game: &GameInfo,
    staging: &staging::state::Staging,
    tool: &Tool,
) -> Result<()> {
    vfs::shim::ensure_shim(&c.paths.data)?;
    begin_vfs_run(c, game, staging)?;
    record_tool_vfs_session(game, staging, tool)
}

fn spawn_tool_session(
    game: &GameInfo,
    staging: &staging::state::Staging,
    command: std::process::Command,
    tool: &Tool,
) -> Result<Child> {
    let result = (|| -> Result<Child> {
        staging
            .spawn_session(
                command,
                staging::state::RunKind::Tool,
                Some(tool.id.clone()),
                Some(tool.name.clone()),
            )
            .with_context(|| tr!("Could not start the tool.", "Не удалось запустить инструмент."))
    })();
    match result {
        Ok(child) => Ok(child),
        Err(error) => Err(finish_failed_vfs_run(game, staging, error)),
    }
}

fn finish_failed_vfs_run(
    game: &GameInfo,
    staging: &staging::state::Staging,
    error: anyhow::Error,
) -> anyhow::Error {
    match staging.finish_run_locked(&game.root()) {
        Ok(()) => error,
        Err(cleanup_error) => {
            error.context(format!("VFS cleanup also failed: {cleanup_error:#}"))
        }
    }
}

fn open_tool_watched_lock(
    game: &GameInfo,
    staging: &staging::state::Staging,
) -> Result<std::fs::File> {
    match std::fs::File::open(&staging.paths.lock) {
        Ok(watched) => Ok(watched),
        Err(error) => Err(finish_failed_vfs_run(game, staging, error.into())),
    }
}

fn launch_tool_run(
    c: &mut Core,
    game: &GameInfo,
    staging: &staging::state::Staging,
    tool: &Tool,
    command: std::process::Command,
) -> Result<(std::fs::File, Child)> {
    begin_tool_vfs_run(c, game, staging, tool)?;
    let watched = open_tool_watched_lock(game, staging)?;
    let child = spawn_tool_session(game, staging, command, tool)?;
    Ok((watched, child))
}

#[tauri::command]
async fn run_tool(app: AppHandle, core: State<'_, AppCore>, id: String) -> Res<StateView> {
    let app_core = core.inner().clone();
    with_core(&core, move |c| {
        let game = c.require_game()?;
        let tool = c
            .db
            .tools
            .iter()
            .find(|tool| tool.id == id)
            .cloned()
            .ok_or_else(|| anyhow!(tr!("Tool not found", "Инструмент не найден")))?;
        let mods_root = c.mods_dir();
        let plan = plan::build_with_overwrite(&c.db, &c.profile, &game, &mods_root, Some(&c.paths.overwrite));
        let command = tools::command(
            &tool,
            &game,
            &c.db.settings,
            &c.paths.data,
            &c.paths.overwrite,
            &plan,
            &mods_root,
        )?;
        game::require_scope_manager()?;
        let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
        let operation = staging.lock_operation()?;
        staging.ensure_run_stopped()?;
        if !staging::launch::try_begin_run(&app_core.staging_watch) {
            bail!(tr!(
                "An S2MM-owned process is already running. Stop it first.",
                "Уже запущен процесс S2MM. Сначала остановите его."
            ));
        }
        let result = (|| -> Result<StateView> {
            let (watched, child) = launch_tool_run(c, &game, &staging, &tool, command)?;
            drop(operation);
            let state = c.state_view();
            spawn_process_watcher(app.clone(), app_core.clone(), game.root(), staging, watched, child);
            Ok(state)
        })();
        if result.is_err() {
            staging::launch::end_run(&app_core.staging_watch);
        }
        result
    })
    .await
}

#[tauri::command]
async fn stop_run(app: AppHandle, core: State<'_, AppCore>) -> Res<StateView> {
    let app_core = core.inner().clone();
    with_core(&core, move |c| {
        stop_run_impl(c, &app_core, || {
            let _ = app.emit("state-changed", ());
        })
    })
    .await
}

fn stop_run_impl(c: &mut Core, app_core: &AppCore, notify: impl FnOnce()) -> Result<StateView> {
    let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
    let _operation = staging.lock_operation()?;
    let status = staging.status()?;
    let Some(state) = status.run else {
        if game::is_running() {
            bail!(tr!(
                "Stalker 2 was started outside S2MM and cannot be stopped here.",
                "Stalker 2 запущен вне S2MM и не может быть остановлен здесь."
            ));
        }
        return Ok(c.state_view());
    };
    {
        let process = app_core.staging_process.lock().unwrap_or_else(|p| p.into_inner()).upgrade();
        let mut launcher = process.as_ref()
            .filter(|process| matches!(staging.is_watched_run(&process.watched), Ok(true)))
            .map(|process| process.lock_launcher());
        let mut live_at_dispatch = false;
        let mut before_stop = || {
            // Linearize Stop at the nonblocking child check at dispatch, after
            // scope validation. Even an unscheduled watcher cannot miss an
            // earlier exit. The same lock gates watcher reaping/classification
            // until the outcome of this Stop is known.
            live_at_dispatch = launcher.as_mut()
                .is_some_and(|launcher| matches!(launcher.child.try_wait(), Ok(None)));
        };
        let stopped = if let Some(scope) = &state.process_scope {
            staging.stop_scope(scope, before_stop)?
        } else if let Some(token) = &state.process_token {
            before_stop();
            game::stop_session(token)?
        } else {
            if staging.session_running(&state)? {
                bail!(tr!(
                    "S2MM cannot verify the process from the previous version. Close it manually to recover the session.",
                    "S2MM не может проверить процесс предыдущей версии. Закройте его вручную, чтобы восстановить сессию."
                ));
            }
            false
        };
        if let Some(launcher) = launcher.as_mut() {
            launcher.stopped |= stopped && live_at_dispatch;
        }
    }
    if !app_core.staging_watch.load(Ordering::SeqCst) {
        // App restart: there is no watcher to finish the run.
        staging.recover_pending_locked()?;
        notify();
    }
    Ok(c.state_view())
}

struct StagingWatchGuard(Arc<AtomicBool>);

impl Drop for StagingWatchGuard {
    fn drop(&mut self) {
        staging::launch::end_run(&self.0);
    }
}

fn finish_and_clear(
    staging: &staging::state::Staging,
    game_path: &Path,
    watched: &std::fs::File,
    failed_exit: Option<ExitStatus>,
    notify: impl FnOnce(&str, String),
) {
    let finished = staging
        .lock_operation()
        .and_then(|_operation| staging.finish_watched_run_locked(game_path, watched));
    match finished {
        Ok(false) => {}
        Ok(true) => {
            eprintln!("staging: VFS run finished");
            if let Some(status) = failed_exit {
                eprintln!("staging: owned process failed: {status}");
                notify(
                    "error",
                    tr!(
                        "The launched process exited unsuccessfully ({status}). The VFS run was cleaned up.",
                        "Запущенный процесс завершился с ошибкой ({status}). VFS-запуск очищен.",
                        status = status
                    ),
                );
                return;
            }
            notify(
                "success",
                tr!(
                    "VFS run finished. Changes remain in Overwrite.",
                    "VFS-запуск завершён. Изменения сохранены в Overwrite."
                ),
            );
        }
        Err(error) => {
            eprintln!("staging: VFS finish failed: {error:#}");
            let message = if let Some(status) = failed_exit {
                tr!(
                    "The launched process exited unsuccessfully ({status}) and VFS cleanup failed: {error:#}. The run is kept for recovery.",
                    "Запущенный процесс завершился с ошибкой ({status}), и не удалось очистить VFS: {error:#}. Запуск сохранён для восстановления.",
                    status = status, error = error
                )
            } else {
                tr!(
                    "VFS cleanup after process exit failed: {error:#}. The run is kept for recovery.",
                    "Очистка VFS после завершения процесса не удалась: {error:#}. Запуск сохранён для восстановления.",
                    error = error
                )
            };
            notify("error", message);
        }
    }
}

struct WatchedProcess {
    watched: std::fs::File,
    launcher: Mutex<WatchedLauncher>,
}

struct WatchedLauncher {
    child: Child,
    stopped: bool,
}

impl WatchedProcess {
    fn register(app_core: &AppCore, watched: std::fs::File, child: Child) -> Arc<Self> {
        let process = Arc::new(Self {
            watched,
            launcher: Mutex::new(WatchedLauncher { child, stopped: false }),
        });
        *app_core.staging_process.lock().unwrap_or_else(|p| p.into_inner()) = Arc::downgrade(&process);
        process
    }

    fn lock_launcher(&self) -> MutexGuard<'_, WatchedLauncher> {
        self.launcher.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn wait_for_failure(&self) -> std::io::Result<Option<ExitStatus>> {
        loop {
            {
                let mut launcher = self.lock_launcher();
                if let Some(status) = launcher.child.try_wait()? {
                    return Ok((!status.success() && !launcher.stopped).then_some(status));
                }
            }
            // Do not block Stop (or hold the core or staging lock) while
            // waiting on a live launcher.
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

fn spawn_process_watcher(
    app: AppHandle,
    app_core: AppCore,
    game_path: PathBuf,
    staging: staging::state::Staging,
    watched: std::fs::File,
    child: Child,
) {
    let process = WatchedProcess::register(&app_core, watched, child);
    std::thread::spawn(move || {
        let _guard = StagingWatchGuard(app_core.staging_watch.clone());
        finish_owned_process(
            &staging, &game_path, &process,
            || wait_for_owned_shutdown(&staging),
            |kind, message| notice(&app, kind, message),
        );
        let _ = app.emit("state-changed", ());
    });
}

fn finish_owned_process(
    staging: &staging::state::Staging,
    game_path: &Path,
    process: &WatchedProcess,
    wait_for_shutdown: impl FnOnce(),
    notify: impl FnOnce(&str, String),
) {
    match process.wait_for_failure() {
        Ok(failed_exit) => {
            wait_for_shutdown();
            finish_and_clear(staging, game_path, &process.watched, failed_exit, notify);
        }
        Err(error) => {
            eprintln!("staging: process wait failed: {error:#}");
            notify(
                "error",
                tr!(
                    "Could not wait for the process: {error:#}. The run is kept for recovery.",
                    "Не удалось дождаться завершения процесса: {error:#}. Запуск сохранён для восстановления.",
                    error = error
                ),
            );
        }
    }
}

fn wait_for_owned_shutdown(staging: &staging::state::Staging) {
    let started = std::time::Instant::now();
    staging::launch::wait_for_shutdown(
        || staging.ensure_run_stopped().is_err(),
        || started.elapsed(),
        std::thread::sleep,
    );
}

fn save_tool_paths(c: &Core, tool: &Tool) -> Result<(PathBuf, Option<PathBuf>)> {
    let Some(game) = c.game().filter(|game| game.valid) else {
        let path = tools::validated_path(&tool.path)?;
        let work_dir = tool
            .work_dir
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(tools::expand_path);
        if let Some(dir) = &work_dir {
            if !dir.is_absolute() {
                bail!(tr!(
                    "The working directory must be absolute: {}",
                    "Рабочая папка должна быть абсолютной: {}",
                    dir.display()
                ));
            }
            if !dir.is_dir() {
                bail!(tr!(
                    "Working directory not found: {}",
                    "Рабочая папка не найдена: {}",
                    dir.display()
                ));
            }
        }
        return Ok((path, work_dir));
    };
    let mods_root = c.mods_dir();
    let plan = plan::build_with_overwrite(&c.db, &c.profile, &game, &mods_root, Some(&c.paths.overwrite));
    let resolved = tools::resolve_paths(tool, &game, &plan, &c.paths.overwrite, &mods_root)?;
    Ok((resolved.program, resolved.work_dir))
}

#[tauri::command]
async fn save_tool(core: State<'_, AppCore>, tool: Tool) -> Res<StateView> {
    with_core(&core, move |c| {
        let (path, work_dir) = save_tool_paths(c, &tool)?;
        let name = if tool.name.trim().is_empty() {
            path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| "Tool".into())
        } else {
            tool.name.trim().to_string()
        };
        let id = if tool.id.trim().is_empty() {
            uuid::Uuid::new_v4().simple().to_string()
        } else {
            tool.id.trim().to_string()
        };
        let saved = Tool {
            id: id.clone(),
            name,
            path: path.to_string_lossy().into_owned(),
            args: tool.args.trim().to_string(),
            work_dir: work_dir.map(|dir| dir.to_string_lossy().into_owned()),
        };
        if let Some(existing) = c.db.tools.iter_mut().find(|entry| entry.id == id) {
            *existing = saved;
        } else {
            c.db.tools.push(saved);
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn remove_tool(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        c.db.tools.retain(|tool| tool.id != id);
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

fn normalized(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Moves the staged mod library to `target`. The setting is only changed after a
/// successful move, so a failed migration leaves the current library in place.
fn migrate_library(c: &Core, target: &Path) -> Result<()> {
    if !target.is_absolute() {
        bail!(tr!(
            "The library folder must be an absolute path.",
            "Папка библиотеки должна быть абсолютным путём."
        ));
    }
    let old = c.mods_dir();
    let old_n = normalized(&old);
    let target_n = normalized(target);
    if old_n == target_n {
        return Ok(());
    }
    if target_n.starts_with(&old_n) || old_n.starts_with(&target_n) {
        bail!(tr!(
            "The library folder must not be inside the current library.",
            "Папка библиотеки не должна находиться внутри текущей библиотеки."
        ));
    }
    if let Some(game) = c.game().filter(|game| game.valid) {
        let game_root = normalized(&game.root());
        if target_n.starts_with(&game_root) || game_root.starts_with(&target_n) {
            bail!(tr!(
                "The library folder must not be inside the game folder.",
                "Папка библиотеки не должна находиться внутри папки игры."
            ));
        }
        if game::is_running() {
            bail!(tr!(
                "Close the game before moving the library.",
                "Закройте игру перед перемещением библиотеки."
            ));
        }
    }
    if target.exists() {
        if !target.is_dir() {
            bail!(tr!(
                "The target path is not a folder.",
                "Целевой путь не является папкой."
            ));
        }
        if std::fs::read_dir(target)?.next().is_some() {
            bail!(tr!(
                "The target folder is not empty. Choose an empty folder.",
                "Целевая папка не пуста. Выберите пустую папку."
            ));
        }
    } else {
        std::fs::create_dir_all(target)?;
    }
    if !old.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(&old)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in entries {
        let src = entry.path();
        let dest = target.join(entry.file_name());
        if dest.exists() {
            for (source, destination) in moved.iter().rev() {
                let _ = util::move_path(destination, source);
            }
            bail!(tr!(
                "The target folder already contains “{}”.",
                "В целевой папке уже есть «{}».",
                entry.file_name().to_string_lossy()
            ));
        }
        if let Err(e) = util::move_path(&src, &dest) {
            for (source, destination) in moved.iter().rev() {
                let _ = util::move_path(destination, source);
            }
            return Err(e).with_context(|| {
                tr!(
                    "Moving library to {}",
                    "Перемещение библиотеки в {}",
                    target.display()
                )
            });
        }
        moved.push((src, dest));
    }
    let _ = std::fs::remove_dir(&old);
    Ok(())
}

fn set_mod_library_impl(c: &mut Core, path: Option<String>) -> Result<PathBuf> {
    let chosen = path
        .as_ref()
        .map(|path| path.trim())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let target = chosen.clone().unwrap_or_else(|| c.paths.mods.clone());
    ensure_no_active_run(c)?;
    migrate_library(c, &target)?;
    c.db.settings.library_dir = chosen.map(|path| path.to_string_lossy().into_owned());
    c.save()?;
    Ok(target)
}

#[tauri::command]
async fn set_mod_library(app: AppHandle, core: State<'_, AppCore>, path: Option<String>) -> Res<StateView> {
    let (state, target) = with_core(&core, move |c| {
        let target = set_mod_library_impl(c, path)?;
        Ok((c.state_view(), target))
    })
    .await?;
    let _ = app.asset_protocol_scope().allow_directory(&target, true);
    Ok(state)
}

#[tauri::command]
async fn open_location(_app: AppHandle, core: State<'_, AppCore>, what: String) -> Res<()> {
    let path = with_core(&core, move |c| {
        let p: PathBuf = match what.as_str() {
            "game" => c.require_game()?.root(),
            "mods" => {
                let g = c.require_game()?;
                let p = g.abs(&g.mods_dir);
                std::fs::create_dir_all(&p)?;
                p
            }
            "config" => PathBuf::from(c.game().and_then(|g| g.config_dir).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?),
            "data" => c.paths.data.clone(),
            "library" => {
                let p = c.mods_dir();
                if !p.is_dir() {
                    bail!(tr!("Library folder not found", "Папка библиотеки не найдена"));
                }
                p
            }
            "downloads" => c.paths.downloads.clone(),
            other => match other.strip_prefix("mod:") {
                Some(id) => {
                    let e = c.db.find_mod(id).ok_or_else(|| anyhow!(tr!("Mod not found", "Мод не найден")))?;
                    util::join_rel(&library::mod_content_dir(&c.mods_dir(), id), &e.layout.root)
                }
                None => bail!(tr!("Unknown location", "Неизвестное расположение")),
            },
        };
        std::fs::create_dir_all(&p).ok();
        Ok(p)
    })
    .await?;
    util::open_external(&path.to_string_lossy()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_url(_app: AppHandle, url: String) -> Res<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(tr!("Invalid URL", "Недопустимый URL"));
    }
    util::open_external(&url).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- mods

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddResult {
    state: StateView,
    added: Vec<String>,
    errors: Vec<String>,
}

fn ensure_no_active_run_with(c: &Core, is_game_running: impl Fn() -> bool) -> Result<()> {
    let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
    if staging.status()?.running || is_game_running() {
        bail!(tr!(
            "Stop the running game or tool before changing the mod library or separators.",
            "Остановите запущенную игру или инструмент перед изменением библиотеки модов или разделителей."
        ));
    }
    Ok(())
}

fn ensure_no_active_run(c: &Core) -> Result<()> {
    ensure_no_active_run_with(c, || game::is_running())
}

fn rewrite_downloads_replace(c: &Core, old_id: &str, new_id: &str) -> Result<()> {
    let path = c.paths.data.join("downloads.json");
    if path.is_file() {
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        if let Some(list) = value.as_array_mut() {
            let mut changed = false;
            for item in list {
                let Some(object) = item.as_object_mut() else {
                    continue;
                };
                if object.get("replace").and_then(|value| value.as_str()) == Some(old_id) {
                    object.insert("replace".into(), serde_json::Value::String(new_id.to_string()));
                    changed = true;
                }
            }
            if changed {
                write_json(&path, &value)?;
            }
        }
    }
    let mut downloads = c.downloads.lock().unwrap_or_else(|p| p.into_inner());
    for download in downloads.iter_mut() {
        if download.replace.as_deref() == Some(old_id) {
            download.replace = Some(new_id.to_string());
        }
    }
    Ok(())
}

fn rename_mod_core(c: &mut Core, id: &str, display_name: &str) -> Result<String> {
    if c.db.find_mod(id).is_none() {
        bail!(tr!("Mod not found", "Мод не найден"));
    }
    let base = library::safe_mod_folder_name(display_name);
    let mut taken = library::existing_folder_names(&c.mods_dir());
    taken.remove(id);
    let new_name = storage_format::unique_folder_name(&base, &taken);
    if new_name == id {
        return Ok(id.to_string());
    }
    ensure_no_active_run(c)?;
    library::rename_mod_folder(&c.mods_dir(), id, &new_name)?;
    let old = id.to_string();
    let new = new_name.clone();
    let profile_update = |from: &str, to: &str| -> Result<()> {
        profiles::update_all_modlists(&c.profiles_root(), |entries| {
            let mut changed = false;
            for entry in entries.iter_mut() {
                if let ProfileEntry::Mod { id, .. } = entry {
                    if id == from {
                        *id = to.to_string();
                        changed = true;
                    }
                }
            }
            changed
        })
    };
    if let Err(error) = profile_update(&old, &new) {
        let _ = profile_update(&new, &old);
        let _ = library::rename_mod_folder(&c.mods_dir(), &new, &old);
        return Err(error);
    }
    if let Err(error) = rewrite_downloads_replace(c, &old, &new) {
        let _ = profile_update(&new, &old);
        let _ = library::rename_mod_folder(&c.mods_dir(), &new, &old);
        return Err(error);
    }
    for entry in &mut c.db.mods {
        if entry.id == old {
            entry.id = new.clone();
            entry.name = new.clone();
        }
        if entry.generated_from.as_deref() == Some(old.as_str()) {
            entry.generated_from = Some(new.clone());
        }
    }
    for entry in &mut c.profile.entries {
        if let ProfileEntry::Mod { id, .. } = entry {
            if id == &old {
                *id = new.clone();
            }
        }
    }
    Ok(new_name)
}

fn install_one(core: &AppCore, src: &Path, meta: InstallMeta, replace: Option<String>, enable: bool) -> Result<ModEntry> {
    let existing = replace.and_then(|id| core.lock().db.find_mod(&id).cloned());
    let library = core.lock().mods_dir();
    std::fs::create_dir_all(&library)?;
    let backup_dir = core.paths.data.join("meta-ini-backups");
    let (entry, warnings) = install::stage_with_report(
        &library,
        src,
        meta,
        existing.as_ref(),
        Some(&backup_dir),
    )?;
    let mut c = core.lock();
    c.recovery_warnings.extend(warnings);
    c.insert_mod(entry.clone(), enable)?;
    c.save()?;
    Ok(entry)
}

#[tauri::command]
async fn add_mods(core: State<'_, AppCore>, paths: Vec<String>) -> Res<AddResult> {
    let app = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut added = Vec::new();
        let mut errors = Vec::new();
        for p in paths {
            let path = PathBuf::from(&p);
            match install_one(&app, &path, InstallMeta::default(), None, true) {
                Ok(e) => added.push(e.id),
                Err(e) => errors.push(format!("{}: {e:#}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(p))),
            }
        }
        let state = app.lock().state_view();
        AddResult { state, added, errors }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn reinstall_mod(app: AppHandle, core: State<'_, AppCore>, id: String, path: String) -> Res<StateView> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entry = install_one(&core, Path::new(&path), InstallMeta::default(), Some(id), true).map_err(|e| format!("{e:#}"))?;
        emit_needs_setup(&app, &entry);
        Ok(core.lock().state_view())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Reinstalls a mod from its archive in the persistent download history. This
/// repairs mods whose archive was extracted with Windows `\` separators before
/// the extractor normalized them.
#[tauri::command]
async fn reinstall_from_download(app: AppHandle, core: State<'_, AppCore>, id: String) -> Res<StateView> {
    let core = core.inner().clone();
    let state = tauri::async_runtime::spawn_blocking(move || -> Result<StateView> {
        let entry = core
            .lock()
            .db
            .find_mod(&id)
            .cloned()
            .ok_or_else(|| anyhow!(tr!("Mod not found", "Мод не найден")))?;
        let archive_name = entry
            .archive_name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| anyhow!(tr!("No download archive is available for this mod.", "Для этого мода нет архива в загрузках.")))?;
        let listed = core
            .downloads
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|download| download.file_name == archive_name)
            .map(|download| PathBuf::from(&download.path));
        let archive = match listed {
            Some(path) if path.is_file() => path,
            _ => core.paths.downloads.join(&archive_name),
        };
        if !archive.is_file() {
            bail!(tr!(
                "Archive “{name}” was not found in the downloads.",
                "Архив «{name}» не найден в загрузках.",
                name = archive_name
            ));
        }
        let installed = install_one(&core, &archive, InstallMeta::default(), Some(id), true)?;
        emit_needs_setup(&app, &installed);
        let _ = app.emit("state-changed", ());
        Ok(core.lock().state_view())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))?;
    Ok(state)
}

fn remove_mods_impl(c: &mut Core, ids: &[String]) -> Result<()> {
    let library = c.mods_dir();
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        if let Some(entry) = c.db.mods.iter().find(|entry| &entry.id == id) {
            candidates.push((entry.id.clone(), entry.name.clone()));
        }
    }
    if candidates.is_empty() {
        return Ok(());
    }
    ensure_no_active_run(c)?;
    let mut removed: Vec<String> = Vec::new();
    for (id, name) in candidates {
        let dir = library.join(&id);
        if dir.exists() {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                c.recovery_warnings.push(tr!(
                    "Files for “{name}” could not be deleted: {e}",
                    "Не удалось удалить файлы мода «{name}»: {e}",
                    name = name,
                    e = e
                ));
                continue;
            }
        }
        removed.push(id);
    }
    if removed.is_empty() {
        return Ok(());
    }
    let removed_ids: BTreeSet<String> = removed.iter().cloned().collect();
    c.db.mods.retain(|entry| !removed_ids.contains(&entry.id));
    for entry in &mut c.db.mods {
        if entry
            .generated_from
            .as_ref()
            .is_some_and(|generated| removed_ids.contains(generated))
        {
            entry.generated_from = None;
        }
    }
    let ids_for_profiles = removed_ids.clone();
    profiles::update_all_modlists(&c.profiles_root(), |entries| {
        let before = entries.len();
        entries.retain(|entry| match entry {
            ProfileEntry::Mod { id, .. } | ProfileEntry::Separator { id } => {
                !ids_for_profiles.contains(id)
            }
        });
        before != entries.len()
    })?;
    c.load_active_profile()?;
    c.save()?;
    Ok(())
}
#[tauri::command]
async fn remove_mod(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        remove_mods_impl(c, &[id])?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn remove_mods(core: State<'_, AppCore>, ids: Vec<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        remove_mods_impl(c, &ids)?;
        Ok(c.state_view())
    })
    .await
}

fn set_enabled_impl(c: &mut Core, ids: &[String], enabled: bool) -> Result<()> {
    for entry in &mut c.profile.entries {
        if let ProfileEntry::Mod { id, enabled: entry_enabled } = entry {
            if ids.contains(id) {
                *entry_enabled = enabled;
            }
        }
    }
    c.save_active_profile()?;
    c.save()?;
    Ok(())
}

#[tauri::command]
async fn set_enabled(core: State<'_, AppCore>, ids: Vec<String>, enabled: bool) -> Res<StateView> {
    with_core(&core, move |c| {
        set_enabled_impl(c, &ids, enabled)?;
        Ok(c.state_view())
    })
    .await
}
fn profile_entry_id(entry: &ProfileEntry) -> &str {
    match entry {
        ProfileEntry::Mod { id, .. } | ProfileEntry::Separator { id } => id,
    }
}

fn reorder_entries_impl(c: &mut Core, ids: &[String]) -> Result<()> {
    let mut ordered: Vec<ProfileEntry> = Vec::with_capacity(c.profile.entries.len());
    for id in ids {
        if let Some(entry) = c.profile.entries.iter().find(|entry| profile_entry_id(entry) == id)
        {
            if !ordered
                .iter()
                .any(|existing| profile_entry_id(existing) == id)
            {
                ordered.push(entry.clone());
            }
        }
    }
    for entry in &c.profile.entries {
        if !ordered
            .iter()
            .any(|existing| profile_entry_id(existing) == profile_entry_id(entry))
        {
            ordered.push(entry.clone());
        }
    }
    c.profile.entries = ordered;
    c.save_active_profile()?;
    c.save()?;
    Ok(())
}

fn send_mods_to_separator_impl(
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

fn with_rollback_error(primary: anyhow::Error, rollback: Result<()>) -> anyhow::Error {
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

fn create_separator_impl(c: &mut Core, name: &str, above_id: Option<&str>) -> Result<()> {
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

fn rename_separator_impl(c: &mut Core, id: &str, name: &str) -> Result<()> {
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

fn remove_separator_impl(c: &mut Core, id: &str) -> Result<()> {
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

fn set_separator_color_impl(c: &mut Core, id: &str, color: Option<&str>) -> Result<()> {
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

fn set_collapsed_impl(c: &mut Core, ids: &[String], collapsed: bool) -> Result<()> {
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

fn rescan_state_impl(c: &mut Core) -> Result<()> {
    ensure_no_active_run(c)?;
    let root = c.profiles_root();
    let profiles_snapshot = profiles::snapshot_profiles(&root)?;
    let original_db = c.db.clone();
    let original_profile = c.profile.clone();
    let original_warnings = c.recovery_warnings.clone();
    let result = (|| -> Result<()> {
        let library_dir = c.mods_dir();
        let backup_dir = c.paths.data.join("meta-ini-backups");
        let scan = library::scan_with_backup(&library_dir, &c.db.mods, Some(&backup_dir))?;
        let known = library::all_folder_names(&scan);
        c.recovery_warnings.extend(scan.warnings);
        c.db.mods = scan.mods;
        profiles::ensure_default_profile(&root)?;
        let names = profiles::scan_profiles(&root);
        if !names.is_empty() && !names.iter().any(|name| name == &c.db.active_profile) {
            c.db.active_profile = names[0].clone();
        }
        for name in &names {
            profiles::load_profile(&root, name, &known)?;
        }
        c.load_active_profile()?;
        c.save()?;
        Ok(())
    })();
    if let Err(error) = result {
        let restore = profiles::restore_profiles(&root, &profiles_snapshot);
        c.db = original_db;
        c.profile = original_profile;
        c.recovery_warnings = original_warnings;
        return Err(with_rollback_error(error, restore));
    }
    Ok(())
}

#[tauri::command]
async fn reorder_entries(core: State<'_, AppCore>, ids: Vec<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        reorder_entries_impl(c, &ids)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn create_separator(
    core: State<'_, AppCore>,
    name: String,
    above_id: Option<String>,
) -> Res<StateView> {
    with_core(&core, move |c| {
        create_separator_impl(c, &name, above_id.as_deref())?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn rename_separator(core: State<'_, AppCore>, id: String, name: String) -> Res<StateView> {
    with_core(&core, move |c| {
        rename_separator_impl(c, &id, &name)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn remove_separator(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        remove_separator_impl(c, &id)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn set_separator_color(
    core: State<'_, AppCore>,
    id: String,
    color: Option<String>,
) -> Res<StateView> {
    with_core(&core, move |c| {
        set_separator_color_impl(c, &id, color.as_deref())?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn set_collapsed(
    core: State<'_, AppCore>,
    ids: Vec<String>,
    collapsed: bool,
) -> Res<StateView> {
    with_core(&core, move |c| {
        set_collapsed_impl(c, &ids, collapsed)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn send_mods_to_separator(
    core: State<'_, AppCore>,
    ids: Vec<String>,
    separator_id: String,
) -> Res<StateView> {
    with_core(&core, move |c| {
        send_mods_to_separator_impl(c, &ids, &separator_id)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn rescan_state(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, move |c| {
        rescan_state_impl(c)?;
        Ok(c.state_view())
    })
    .await
}
#[tauri::command]
async fn set_selection(core: State<'_, AppCore>, id: String, selection: BTreeMap<String, Vec<String>>) -> Res<StateView> {
    with_core(&core, move |c| {
        let m = c.db.find_mod_mut(&id).ok_or_else(|| anyhow!(tr!("Mod not found", "Мод не найден")))?;
        m.selection = selection;
        m.needs_setup = false;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModPatch {
    name: Option<String>,
    version: Option<String>,
    notes: Option<String>,
    category: Option<String>,
    nexus_mod_id: Option<u64>,
    excluded_files: Option<Vec<String>>,
    dll_targets: Option<BTreeMap<String, String>>,
    forced_files: Option<BTreeMap<String, String>>,
    forced_dirs: Option<BTreeMap<String, String>>,
}

fn update_mod_impl(c: &mut Core, id: &str, patch: ModPatch) -> Result<(StateView, String)> {
    let ModPatch {
        name,
        version,
        notes,
        category,
        nexus_mod_id,
        excluded_files,
        dll_targets,
        forced_files,
        forced_dirs,
    } = patch;
    let forced_clean: Option<BTreeMap<String, String>> = forced_files
        .map(|files| {
            let mut clean = BTreeMap::new();
            for (logical, target) in files {
                let logical = logical.trim().to_string();
                if logical.is_empty() {
                    continue;
                }
                let target = target.trim();
                if target.is_empty() {
                    clean.insert(logical, String::new());
                    continue;
                }
                let Some(target) = plan::normalize_forced_target(target) else {
                    bail!(tr!(
                        "Invalid target path: {target}",
                        "Недопустимый целевой путь: {target}",
                        target = target
                    ));
                };
                clean.insert(logical, target);
            }
            Ok(clean)
        })
        .transpose()?;
    let forced_dirs_clean: Option<BTreeMap<String, String>> = forced_dirs
        .map(|dirs| {
            let mut clean = BTreeMap::new();
            for (logical, target) in dirs {
                let logical = logical.trim().to_string();
                if logical.is_empty() {
                    continue;
                }
                let Some(target) = plan::normalize_forced_target(&target) else {
                    bail!(tr!(
                        "Invalid target folder: {target}",
                        "Недопустимая целевая папка: {target}",
                        target = target
                    ));
                };
                clean.insert(logical, target);
            }
            Ok(clean)
        })
        .transpose()?;
    let dll_clean: Option<BTreeMap<String, String>> = dll_targets
        .map(|targets| {
            let mut clean = BTreeMap::new();
            for (logical, name) in targets {
                let logical = logical.trim().to_string();
                let lower = logical.to_lowercase();
                if logical.is_empty() || !lower.ends_with(".dll") {
                    bail!(tr!(
                        "Only DLL files can be assigned an injection name.",
                        "Имя инъекции можно задать только для DLL-файлов."
                    ));
                }
                let Some(name) = plan::injection_name(&name) else {
                    bail!(tr!(
                        "Unknown DLL injection name: {name}",
                        "Неизвестное имя инъекции DLL: {name}",
                        name = name
                    ));
                };
                let original = lower.rsplit('/').next().unwrap_or("").to_string();
                if name != original {
                    clean.insert(logical, name);
                }
            }
            let mut used = BTreeSet::new();
            for name in clean.values() {
                if !used.insert(name.clone()) {
                    bail!(tr!(
                        "The injection name {name} is assigned twice within this mod.",
                        "Имя инъекции {name} назначено в этом моде дважды.",
                        name = name
                    ));
                }
            }
            Ok(clean)
        })
        .transpose()?;
    if c.db.find_mod(id).is_none() {
        bail!(tr!("Mod not found", "Мод не найден"));
    }
    let original_db = c.db.clone();
    let original_profile = c.profile.clone();
    let original_meta_path = library::mod_content_dir(&c.mods_dir(), id).join("meta.ini");
    let original_meta = std::fs::read(&original_meta_path).ok();
    let mut renamed_to: Option<String> = None;
    let target_id = if let Some(display) = name
        .as_deref()
        .map(str::trim)
        .filter(|display| !display.is_empty())
    {
        let renamed = rename_mod_core(c, id, display)?;
        if renamed != id {
            renamed_to = Some(renamed.clone());
        }
        renamed
    } else {
        id.to_string()
    };
    let step = (move |c: &mut Core, target_id: &str| -> Result<StateView> {
        let m = c
            .db
            .find_mod_mut(target_id)
            .ok_or_else(|| anyhow!(tr!("Mod not found", "Мод не найден")))?;
        if let Some(v) = version {
            m.version = Some(v).filter(|v| !v.trim().is_empty());
        }
        if let Some(n) = notes {
            m.notes = n;
        }
        if let Some(cat) = category {
            m.category = Some(cat).filter(|c| !c.trim().is_empty());
        }
        if let Some(nid) = nexus_mod_id {
            m.nexus = (nid > 0).then(|| NexusRef {
                game_domain: game::NEXUS_DOMAIN.into(),
                mod_id: nid,
                file_id: None,
            });
            m.update = None;
        }
        if let Some(files) = excluded_files {
            m.excluded_files = files
                .into_iter()
                .filter(|path| !path.trim().is_empty())
                .collect();
        }
        if let Some(clean) = forced_clean {
            m.forced_files = clean;
        }
        if let Some(clean) = forced_dirs_clean {
            m.forced_dirs = clean;
        }
        if let Some(clean) = dll_clean {
            m.dll_targets = clean;
        }
        let entry = c
            .db
            .find_mod(target_id)
            .cloned()
            .ok_or_else(|| anyhow!(tr!("Mod not found", "Мод не найден")))?;
        let meta_path = library::mod_content_dir(&c.mods_dir(), target_id).join("meta.ini");
        let backup_dir = c.paths.data.join("meta-ini-backups");
        if let Some(warning) =
            library::write_meta_with_backup(&meta_path, &entry, Some(&backup_dir))?
        {
            c.recovery_warnings.push(warning);
        }
        c.save()?;
        Ok(c.state_view())
    })(c, &target_id);
    match step {
        Ok(state) => Ok((state, target_id)),
        Err(error) => {
            if let Some(new_id) = renamed_to.as_deref() {
                let old_id = id.to_string();
                let new_id_owned = new_id.to_string();
                let _ = profiles::update_all_modlists(&c.profiles_root(), |entries| {
                    let mut changed = false;
                    for entry in entries.iter_mut() {
                        if let ProfileEntry::Mod { id, .. } = entry {
                            if id == &new_id_owned {
                                *id = old_id.clone();
                                changed = true;
                            }
                        }
                    }
                    changed
                });
                let _ = rewrite_downloads_replace(c, &new_id_owned, &old_id);
                let _ = library::rename_mod_folder(&c.mods_dir(), &new_id_owned, &old_id);
            }
            let restore_meta_path = library::mod_content_dir(&c.mods_dir(), id).join("meta.ini");
            match &original_meta {
                Some(bytes) => {
                    let _ = crate::util::write_bytes(&restore_meta_path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(&restore_meta_path);
                }
            }
            c.db = original_db.clone();
            c.profile = original_profile;
            if let Err(restore_error) = persistence::write_recovery(&c.paths.data, &original_db) {
                let message = tr!(
                    "Restoring the previous recovery snapshot failed: {restore_error:#}",
                    "Не удалось восстановить предыдущий снимок восстановления: {restore_error:#}"
                );
                return Err(error.context(message));
            }
            Err(error)
        }
    }
}

#[tauri::command]
async fn update_mod(core: State<'_, AppCore>, id: String, patch: ModPatch) -> Res<StateView> {
    with_core(&core, move |c| Ok(update_mod_impl(c, &id, patch)?.0)).await
}

fn target_basename(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_lowercase()
}

/// Targets of a mod keyed by file name. Used to give a generated patch the same
/// game path as the mod it patches.
fn dense_priority(profile: &ProfileData, id: &str) -> usize {
    let mut prio = 0usize;
    for entry in &profile.entries {
        if let ProfileEntry::Mod { id: entry_id, .. } = entry {
            prio += 1;
            if entry_id == id {
                return prio;
            }
        }
    }
    1
}
fn targets_by_name(
    db: &Db,
    profile: &ProfileData,
    g: &GameInfo,
    library: &Path,
    id: &str,
) -> BTreeMap<String, String> {
    let prio = dense_priority(profile, id);
    let (files, _) = plan::plan_mod(db, g, library, id, prio);
    let mut map = BTreeMap::new();
    for f in files {
        map.entry(target_basename(&f.target)).or_insert(f.target);
    }
    map
}

fn fixed_targets_for_generated(
    db: &Db,
    profile: &ProfileData,
    g: &GameInfo,
    library: &Path,
    generated_id: &str,
    base_id: &str,
) -> Result<BTreeMap<String, String>> {
    let base = targets_by_name(db, profile, g, library, base_id);
    let (files, _) = plan::plan_mod(db, g, library, generated_id, 1);
    let mut fixed = BTreeMap::new();
    for f in files {
        if let Some(target) = base.get(&target_basename(&f.target)) {
            fixed.insert(f.logical, target.clone());
        }
    }
    if fixed.is_empty() {
        bail!(tr!(
            "No file of the generated mod matches “{}”.",
            "Ни один файл сгенерированного мода не совпадает с «{}».",
            db.find_mod(base_id).map(|m| m.name.clone()).unwrap_or_default()
        ));
    }
    Ok(fixed)
}

fn move_after_base(c: &mut Core, generated_id: &str, base_id: &str) -> Result<()> {
    let generated = generated_id.to_string();
    let base = base_id.to_string();
    profiles::update_all_modlists(&c.profiles_root(), |entries| {
        let Some(pos) = entries.iter().position(
            |entry| matches!(entry, ProfileEntry::Mod { id, .. } if id == &generated),
        ) else {
            return false;
        };
        let item = entries.remove(pos);
        let insert = entries
            .iter()
            .position(|entry| matches!(entry, ProfileEntry::Mod { id, .. } if id == &base))
            .map(|index| index + 1)
            .unwrap_or(entries.len());
        entries.insert(insert, item);
        true
    })?;
    c.load_active_profile()?;
    Ok(())
}
fn attach_generated_impl(c: &mut Core, generated_id: &str, base_id: &str) -> Result<()> {
    if generated_id == base_id {
        bail!(tr!("A mod cannot be its own patch.", "Мод не может быть патчем самого себя."));
    }
    let g = c.require_game()?;
    let library = c.mods_dir();
    if c.db.find_mod(base_id).is_none() || c.db.find_mod(generated_id).is_none() {
        bail!(tr!("Mod not found", "Мод не найден"));
    }
    let fixed = fixed_targets_for_generated(&c.db, &c.profile, &g, &library, generated_id, base_id)?;
    let base_name = c.db.find_mod(base_id).map(|m| m.name.clone()).unwrap_or_default();
    let current_name = c.db.find_mod(generated_id).map(|m| m.name.clone()).unwrap_or_default();
    let generated_id = if !current_name.to_lowercase().contains("patch") {
        rename_mod_core(c, generated_id, &format!("{base_name} - patch"))?
    } else {
        generated_id.to_string()
    };
    if let Some(entry) = c.db.find_mod_mut(&generated_id) {
        entry.generated_from = Some(base_id.to_string());
        entry.fixed_targets = fixed;
        entry.updated_at = now();
    }
    move_after_base(c, &generated_id, base_id)?;
    c.save()
}
fn adopt_generated_impl(c: &mut Core, path: &str, base_id: &str) -> Result<String> {
    let g = c.require_game()?;
    let library = c.mods_dir();
    let rel = path.replace('\\', "/");
    if !rel.starts_with(&format!("{}/", g.mods_dir)) {
        bail!(tr!("The file is not inside ~mods.", "Файл находится не в ~mods."));
    }
    let abs = g.abs(&rel);
    if !abs.is_file() {
        bail!(tr!("File not found: {}", "Файл не найден: {}", rel));
    }
    let base_name = c
        .db
        .find_mod(base_id)
        .map(|m| m.name.clone())
        .ok_or_else(|| anyhow!(tr!("Base mod not found", "Базовый мод не найден")))?;
    let backup_dir = c.paths.data.join("meta-ini-backups");
    let (entry, warnings) = install::stage_with_report(
        &library,
        &abs,
        InstallMeta {
            name: Some(format!("{base_name} - patch")),
            ..Default::default()
        },
        None,
        Some(&backup_dir),
    )?;
    c.recovery_warnings.extend(warnings);
    let id = entry.id.clone();
    c.db.mods.push(entry.clone());
    let fixed = match fixed_targets_for_generated(&c.db, &c.profile, &g, &library, &id, base_id) {
        Ok(v) => v,
        Err(e) => {
            c.db.mods.pop();
            let _ = std::fs::remove_dir_all(library.join(&id));
            return Err(e);
        }
    };
    c.db.mods.pop();
    let mut entry = entry;
    entry.generated_from = Some(base_id.to_string());
    entry.fixed_targets = fixed;
    entry.updated_at = now();
    c.insert_mod(entry, true)?;
    move_after_base(c, &id, base_id)?;
    let _ = std::fs::remove_file(&abs);
    c.save()?;
    Ok(id)
}
fn overwrite_relative(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_string()
}

fn overwrite_mod_logical(path: &str) -> String {
    let p = overwrite_relative(path);
    for prefix in [
        "Stalker2/Content/Paks/~mods/",
        "Stalker2/Mods/",
        "Stalker2/Binaries/Win64/",
        "Stalker2/",
        "~mods/",
    ] {
        if let Some(rest) = p.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    p
}

fn overwrite_import_impl(c: &mut Core, paths: &[String]) -> Result<usize> {
    let g = c.require_game()?;
    let root = c.overwrite_dir();
    let mut n = 0;
    for path in paths {
        let rel = overwrite_relative(path);
        if rel.is_empty() {
            continue;
        }
        let dst = roots::overwrite_path(&root, &rel).with_context(|| {
            tr!("Unsupported Overwrite path: {}", "Неподдерживаемый путь в Overwrite: {}", rel)
        })?;
        let src = g.abs(&rel);
        if !src.is_file() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&src, &dst)?;
        std::fs::remove_file(&src)?;
        n += 1;
    }
    if n > 0 {
        c.save()?;
    }
    Ok(n)
}

fn overwrite_sync_impl(c: &mut Core, mod_id: &str, only: Option<&str>) -> Result<usize> {
    let g = c.require_game()?;
    let library = c.mods_dir();
    let root_layout = c.db.find_mod(mod_id).is_some_and(|entry| entry.root_layout);
    let prio = dense_priority(&c.profile, mod_id);
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    if !root_layout {
        let (planned, _) = plan::plan_mod(&c.db, &g, &library, mod_id, prio);
        for f in planned {
            by_name.entry(target_basename(&f.target)).or_insert(f.logical);
        }
    }
    let only = only.map(overwrite_relative);
    let files = c.overwrite_files();
    let mut n = 0;
    for rel in files {
        let logical = overwrite_relative(&rel);
        if let Some(only) = &only {
            if !logical.eq_ignore_ascii_case(only) {
                continue;
            }
        }
        let storage_rel = roots::overwrite_rel(&logical).with_context(|| {
            tr!("Unsupported Overwrite path: {}", "Неподдерживаемый путь в Overwrite: {}", logical)
        })?;
        let src = c.overwrite_dir().join(&storage_rel);
        if !src.is_file() {
            continue;
        }
        let target_rel = if root_layout {
            storage_rel
        } else {
            by_name
                .get(&target_basename(&logical))
                .cloned()
                .unwrap_or_else(|| overwrite_mod_logical(&logical))
        };
        let dst = library::mod_content_dir(&library, mod_id).join(&target_rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = dst.with_extension("overwrite.tmp");
        std::fs::copy(&src, &tmp)?;
        std::fs::rename(&tmp, &dst)?;
        let _ = std::fs::remove_file(&src);
        n += 1;
    }
    if n > 0 {
        if let Some(entry) = c.db.find_mod_mut(mod_id) {
            entry.updated_at = now();
        }
        c.save()?;
    }
    Ok(n)
}

fn rollback_overwrite_transfer(
    moved: Vec<(PathBuf, PathBuf)>,
    tmp: &Path,
    final_dir: &Path,
) -> Result<()> {
    let mut failures = Vec::new();
    for (src, dst) in moved.into_iter().rev() {
        if let Some(parent) = src.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                failures.push(format!("{}: {error}", parent.display()));
                continue;
            }
        }
        if let Err(error) = crate::util::move_path(&dst, &src) {
            failures.push(format!("{}: {error}", src.display()));
        }
    }
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(tmp);
        let _ = std::fs::remove_dir_all(final_dir);
        Ok(())
    } else {
        Err(anyhow!(failures.join("; ")))
    }
}

fn overwrite_create_mod_impl(c: &mut Core, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!(tr!("Name must not be empty", "Имя не может быть пустым"));
    }
    let overwrite_root = c.overwrite_dir();
    let mut transfers: Vec<(String, String)> = Vec::new();
    for logical in c.overwrite_files() {
        let virtual_rel = overwrite_relative(&logical);
        let root_rel = roots::overwrite_rel(&virtual_rel).with_context(|| {
            tr!("Unsupported Overwrite path: {}", "Неподдерживаемый путь в Overwrite: {}", virtual_rel)
        })?;
        if overwrite_root.join(&root_rel).is_file() {
            transfers.push((root_rel.clone(), root_rel));
        }
    }
    if transfers.is_empty() {
        bail!(tr!("Overwrite is empty", "Overwrite пуст"));
    }
    let library = c.mods_dir();
    std::fs::create_dir_all(&library).with_context(|| {
        tr!("Creating the mod library folder {}", "Создание папки библиотеки модов {}", library.display())
    })?;
    let taken = library::existing_folder_names(&library);
    let base = library::safe_mod_folder_name(name);
    let folder_name = storage_format::unique_folder_name(&base, &taken);
    let tmp = library.join(format!(".s2mm-tmp-{}", uuid::Uuid::new_v4().simple()));
    let final_dir = library.join(&folder_name);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp).with_context(|| {
        tr!("Creating the new mod folder", "Создание папки нового мода")
    })?;
    let t = now();
    let entry = ModEntry {
        id: folder_name.clone(),
        name: folder_name.clone(),
        version: None,
        author: None,
        summary: None,
        category: None,
        notes: String::new(),
        installed_at: t,
        updated_at: t,
        archive_name: None,
        nexus: None,
        picture_url: None,
        layout: Default::default(),
        root_layout: true,
        selection: Default::default(),
        excluded_files: Default::default(),
        dll_targets: Default::default(),
        forced_files: Default::default(),
        forced_dirs: Default::default(),
        generated_from: None,
        fixed_targets: Default::default(),
        needs_setup: false,
        update: None,
    };
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let backup_dir = c.paths.data.join("meta-ini-backups");
    let result = (|| -> Result<()> {
        for (rel, root_rel) in &transfers {
            let src = overwrite_root.join(rel);
            let dst = tmp.join(root_rel);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).with_context(|| {
                    tr!("Creating the new mod folder", "Создание папки нового мода")
                })?;
            }
            crate::util::move_path(&src, &dst).with_context(|| {
                tr!("Moving Overwrite file {}", "Перемещение файла Overwrite {}", rel)
            })?;
            moved.push((src, dst));
        }
        if let Some(warning) =
            library::write_meta_with_backup(&tmp.join("meta.ini"), &entry, Some(&backup_dir))?
        {
            c.recovery_warnings.push(warning);
        }
        crate::util::move_path(&tmp, &final_dir).with_context(|| {
            tr!("Moving the new mod into the library", "Перемещение нового мода в библиотеку")
        })?;
        Ok(())
    })();
    if let Err(e) = result {
        if let Err(rollback) = rollback_overwrite_transfer(moved, &tmp, &final_dir) {
            return Err(e.context(tr!(
                "Rolling back the Overwrite transfer failed; moved files remain in {} or {}. Rollback errors: {}",
                "Не удалось откатить перенос Overwrite; перемещённые файлы остались в {} или {}. Ошибки отката: {}",
                tmp.display(),
                final_dir.display(),
                rollback
            )));
        }
        return Err(e);
    }
    c.clear_overwrite()?;
    c.insert_mod(entry, true)?;
    c.save()?;
    Ok(folder_name)
}
fn desired_dll_overrides(game: &GameInfo, plan: &plan::Plan) -> BTreeMap<String, String> {
    let prefix = format!("{}/", game.binaries_dir);
    let mut desired = BTreeMap::new();
    for file in &plan.files {
        if file.kind != crate::layout::TargetKind::Binary {
            continue;
        }
        let Some(rest) = file.target.strip_prefix(&prefix) else { continue };
        if rest.contains('/') || rest.contains('\\') {
            continue;
        }
        let lower = rest.to_lowercase();
        if !lower.ends_with(".dll") {
            continue;
        }
        let stem = &lower[..lower.len() - 4];
        if stem.is_empty() || stem == "ue4ss" {
            continue;
        }
        desired.insert(stem.to_string(), "n,b".to_string());
    }
    desired
}

#[tauri::command]
async fn attach_generated(core: State<'_, AppCore>, generated_id: String, base_id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        attach_generated_impl(c, &generated_id, &base_id)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn adopt_generated(core: State<'_, AppCore>, path: String, base_id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        adopt_generated_impl(c, &path, &base_id)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn overwrite_list(core: State<'_, AppCore>) -> Res<Vec<String>> {
    with_core(&core, |c| Ok(c.overwrite_files())).await
}

#[tauri::command]
async fn overwrite_import(core: State<'_, AppCore>, paths: Vec<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        overwrite_import_impl(c, &paths)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn overwrite_sync(core: State<'_, AppCore>, mod_id: String, path: Option<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        overwrite_sync_impl(c, &mod_id, path.as_deref())?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn overwrite_create_mod(core: State<'_, AppCore>, name: String) -> Res<StateView> {
    with_core(&core, move |c| {
        overwrite_create_mod_impl(c, &name)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn overwrite_clear(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, |c| {
        c.clear_overwrite()?;
        Ok(c.state_view())
    })
    .await
}

/// Licenses of all bundled third-party components (generated, see scripts/).
#[tauri::command]
fn third_party_notices() -> &'static str {
    include_str!("../../THIRD_PARTY_NOTICES.md")
}

/// The frontend reports the effective UI language (it resolves "auto").
#[tauri::command]
fn set_language(lang: String) {
    i18n::set(&lang);
}

#[tauri::command]
async fn open_folder(_app: AppHandle, core: State<'_, AppCore>, path: String) -> Res<()> {
    // Only folders inside S2MM's data directory.
    let p = PathBuf::from(&path);
    if !p.starts_with(&core.paths.data) || !p.is_dir() {
        return Err(tr!("Folder not allowed", "Папка не разрешена"));
    }
    util::open_external(&path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_conflicts(core: State<'_, AppCore>) -> Res<ConflictReport> {
    with_core(&core, |c| {
        let g = c.require_game()?;
        let library = c.mods_dir();
        let plan = plan::build_with_overwrite(&c.db, &c.profile, &g, &library, Some(&c.paths.overwrite));
        Ok(plan::conflicts(&plan, &mut c.cache))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileRow {
    logical: String,
    target: String,
    kind: layout::TargetKind,
    size: u64,
    excluded: bool,
    /// The file is a DLL directly in `Binaries/Win64` and can be renamed.
    root_dll: bool,
    /// The chosen injection name, or `None` when the original name is used.
    injection_name: Option<String>,
    /// Injection names that are currently free for this file.
    injection_options: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnmappedRow {
    logical: String,
    target: String,
    forced: bool,
    /// True when the target already exists in the game folder (folders only).
    exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PakRow {
    file: String,
    assets: Vec<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModDetails {
    files: Vec<FileRow>,
    unmapped: Vec<UnmappedRow>,
    unmapped_dirs: Vec<UnmappedRow>,
    paks: Vec<PakRow>,
    config_files: Vec<String>,
    size: u64,
}

#[tauri::command]
async fn mod_details(core: State<'_, AppCore>, id: String) -> Res<ModDetails> {
    with_core(&core, move |c| {
        let g = c.require_game()?;
        let prio = dense_priority(&c.profile, &id);
        let library = c.mods_dir();
        let entry = c.db.find_mod(&id).cloned();
        let excluded = entry.as_ref().map(|entry| entry.excluded_files.clone()).unwrap_or_default();
        let dll_targets = entry.as_ref().map(|entry| entry.dll_targets.clone()).unwrap_or_default();
        let (files, info) = plan::plan_mod_with(&c.db, &g, &library, &id, prio, true);
        let mut unmapped: Vec<UnmappedRow> = info
            .unmapped
            .iter()
            .map(|logical| UnmappedRow {
                logical: logical.clone(),
                target: entry
                    .as_ref()
                    .map(|entry| plan::derived_forced_file_target(entry, logical))
                    .unwrap_or_else(|| plan::default_forced_target(logical)),
                forced: false,
                exists: false,
            })
            .collect();
        for logical in &info.forced {
            let target = entry
                .as_ref()
                .and_then(|entry| plan::resolve_forced_file_target(entry, logical))
                .unwrap_or_else(|| plan::default_forced_target(logical));
            unmapped.push(UnmappedRow { logical: logical.clone(), target, forced: true, exists: false });
        }
        unmapped.sort_by(|a, b| a.logical.to_lowercase().cmp(&b.logical.to_lowercase()));

        let mut dir_set: BTreeSet<String> = BTreeSet::new();
        for logical in info.unmapped.iter().chain(info.forced.iter()) {
            let mut current = logical.replace('\\', "/");
            while let Some((parent, _)) = current.rsplit_once('/') {
                if parent.is_empty() {
                    break;
                }
                dir_set.insert(parent.to_string());
                current = parent.to_string();
            }
        }
        if let Some(entry) = &entry {
            for logical in entry.forced_dirs.keys() {
                let mut current = logical.replace('\\', "/");
                dir_set.insert(current.clone());
                while let Some((parent, _)) = current.rsplit_once('/') {
                    if parent.is_empty() {
                        break;
                    }
                    dir_set.insert(parent.to_string());
                    current = parent.to_string();
                }
            }
        }
        let mut unmapped_dirs: Vec<UnmappedRow> = dir_set
            .into_iter()
            .map(|logical| {
                let forced = entry
                    .as_ref()
                    .and_then(|entry| plan::forced_dir_target(entry, &logical))
                    .is_some();
                let target = entry
                    .as_ref()
                    .and_then(|entry| plan::forced_dir_target(entry, &logical))
                    .unwrap_or_else(|| plan::default_forced_target(&logical));
                let exists = g.abs(&target).is_dir();
                UnmappedRow { logical, target, forced, exists }
            })
            .collect();
        unmapped_dirs.sort_by(|a, b| a.logical.to_lowercase().cmp(&b.logical.to_lowercase()));
        let prefix = format!("{}/", g.binaries_dir);
        // Names occupied by files already in the game folder or by the current plan.
        let mut occupied: BTreeSet<String> = std::fs::read_dir(g.root().join(&g.binaries_dir))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter_map(|entry| entry.file_name().to_str().map(str::to_lowercase))
                    .filter(|name| name.ends_with(".dll"))
                    .collect()
            })
            .unwrap_or_default();
        for f in plan::build_with_overwrite(&c.db, &c.profile, &g, &library, Some(&c.paths.overwrite)).files {
            if let Some(rest) = f.target.strip_prefix(&prefix) {
                if !rest.contains('/') && rest.to_lowercase().ends_with(".dll") {
                    occupied.insert(rest.to_lowercase());
                }
            }
        }
        let files_dir = library::mod_content_dir(&library, &id);
        let mut paks = Vec::new();
        let mut config_files = Vec::new();
        for f in &files {
            let ext = util::ext_lower(&f.logical);
            if ext == "pak" || ext == "utoc" {
                match c.cache.assets(&f.src) {
                    Ok(a) if !a.is_empty() => paks.push(PakRow { file: f.logical.clone(), assets: (*a).clone(), error: None }),
                    Ok(_) => {}
                    Err(e) => paks.push(PakRow { file: f.logical.clone(), assets: Vec::new(), error: Some(e) }),
                }
            }
            if util::is_text_ext(&ext) && f.size < 2_000_000 {
                config_files.push(util::rel_path(&files_dir, &f.src));
            }
        }
        Ok(ModDetails {
            files: files.into_iter().map(|f| {
                let rest = f.target.strip_prefix(&prefix).unwrap_or("");
                let root_dll = f.kind == layout::TargetKind::Binary
                    && !rest.is_empty()
                    && !rest.contains('/')
                    && !rest.contains('\\')
                    && rest.to_lowercase().ends_with(".dll");
                let injection_name = dll_targets
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(&f.logical))
                    .and_then(|(_, name)| plan::injection_name(name));
                let injection_options = if root_dll {
                    let mut free = occupied.clone();
                    free.remove(&rest.to_lowercase());
                    plan::INJECTION_NAMES
                        .iter()
                        .copied()
                        .filter(|name| !free.contains(*name))
                        .map(|name| name.to_string())
                        .collect()
                } else {
                    Vec::new()
                };
                FileRow {
                    excluded: excluded.iter().any(|path| path.eq_ignore_ascii_case(&f.logical)),
                    logical: f.logical,
                    target: f.target,
                    kind: f.kind,
                    size: f.size,
                    root_dll,
                    injection_name,
                    injection_options,
                }
            }).collect(),
            unmapped,
            unmapped_dirs,
            paks,
            config_files,
            size: util::dir_size(&files_dir),
        })
    })
    .await
}

fn safe_mod_path(c: &Core, id: &str, rel: &str) -> Result<PathBuf> {
    let library = c.mods_dir();
    let base = library::mod_content_dir(&library, id).canonicalize()?;
    let p = util::join_rel(&base, rel).canonicalize().context(tr!("File not found", "Файл не найден"))?;
    if !p.starts_with(&base) {
        bail!(tr!("Invalid path", "Недопустимый путь"));
    }
    Ok(p)
}

#[tauri::command]
async fn read_mod_file(core: State<'_, AppCore>, id: String, path: String) -> Res<String> {
    with_core(&core, move |c| {
        let p = safe_mod_path(c, &id, &path)?;
        let bytes = std::fs::read(&p)?;
        Ok(String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes)).into_owned())
    })
    .await
}

#[tauri::command]
async fn write_mod_file(core: State<'_, AppCore>, id: String, path: String, content: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let p = safe_mod_path(c, &id, &path)?;
        std::fs::write(&p, content)?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn import_unmanaged(core: State<'_, AppCore>, files: Vec<String>) -> Res<AddResult> {
    let app = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let game = app.lock().require_game().map_err(|e| format!("{e:#}"))?;
        // Group IoStore siblings by stem.
        let mut groups: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for f in &files {
            if !f.replace('\\', "/").starts_with(&game.mods_dir) {
                continue;
            }
            let p = game.abs(f);
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            groups.entry(stem).or_default().push(p);
        }
        let mut added = Vec::new();
        let mut errors = Vec::new();
        for (stem, paths) in groups {
            let tmp = app.paths.data.join("import-tmp").join(&stem);
            let _ = std::fs::remove_dir_all(&tmp);
            let r: Result<ModEntry> = (|| {
                std::fs::create_dir_all(&tmp)?;
                for p in &paths {
                    std::fs::copy(p, tmp.join(p.file_name().unwrap()))?;
                }
                let entry = install_one(&app, &tmp, InstallMeta { name: Some(paths[0].file_stem().unwrap().to_string_lossy().into_owned()), ..Default::default() }, None, true)?;
                for p in &paths {
                    std::fs::remove_file(p)?;
                }
                Ok(entry)
            })();
            let _ = std::fs::remove_dir_all(&tmp);
            match r {
                Ok(e) => added.push(e.id),
                Err(e) => errors.push(format!("{stem}: {e:#}")),
            }
        }
        let state = app.lock().state_view();
        Ok(AddResult { state, added, errors })
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------- profiles

#[tauri::command]
async fn create_profile(core: State<'_, AppCore>, name: String, copy_current: bool) -> Res<StateView> {
    with_core(&core, move |c| {
        let name = name.trim().to_string();
        let root = c.profiles_root();
        if copy_current {
            profiles::create_profile(&root, &name, Vec::new(), Some(&c.db.active_profile))?;
            c.db.active_profile = name;
            c.load_active_profile()?;
        } else {
            let entries = c
                .profile
                .entries
                .iter()
                .map(|entry| match entry {
                    ProfileEntry::Mod { id, .. } => ProfileEntry::Mod {
                        id: id.clone(),
                        enabled: false,
                    },
                    ProfileEntry::Separator { id } => ProfileEntry::Separator { id: id.clone() },
                })
                .collect();
            profiles::create_profile(&root, &name, entries, None)?;
            c.db.active_profile = name;
            c.load_active_profile()?;
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}
#[tauri::command]
async fn rename_profile(core: State<'_, AppCore>, id: String, name: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let name = name.trim().to_string();
        let root = c.profiles_root();
        profiles::rename_profile(&root, &id, &name)?;
        if c.db.active_profile == id {
            c.db.active_profile = name;
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}
#[tauri::command]
async fn delete_profile(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let root = c.profiles_root();
        let names = profiles::scan_profiles(&root);
        if names.len() <= 1 {
            bail!(tr!("The last remaining profile cannot be deleted", "Нельзя удалить последний оставшийся профиль"));
        }
        if !names.iter().any(|name| name == &id) {
            bail!(tr!("Profile not found", "Профиль не найден"));
        }
        let was_active = c.db.active_profile == id;
        profiles::remove_profile(&root, &id)?;
        if was_active {
            let remaining = profiles::scan_profiles(&root);
            if let Some(next) = remaining.first() {
                c.db.active_profile = next.clone();
                c.load_active_profile()?;
            }
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}
#[tauri::command]
async fn switch_profile(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        let root = c.profiles_root();
        if profiles::scan_profiles(&root).iter().any(|name| name == &id) {
            c.db.active_profile = id;
            c.load_active_profile()?;
            c.save()?;
        }
        Ok(c.state_view())
    })
    .await
}
// ---------------------------------------------------------------- tweaks

fn config_dir(c: &Core) -> Option<PathBuf> {
    let platform = c.game().map(|g| g.platform).unwrap_or(c.db.settings.platform);
    game::config_dir(platform, &c.db.settings)
}

#[tauri::command]
async fn get_tweaks(core: State<'_, AppCore>) -> Res<tweaks::TweakState> {
    with_core(&core, |c| Ok(tweaks::read(config_dir(c).as_deref()))).await
}

#[tauri::command]
async fn set_tweaks(core: State<'_, AppCore>, changes: BTreeMap<String, Option<String>>) -> Res<tweaks::TweakState> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::write(&dir, &changes, c.db.settings.protect_engine_ini)?;
        Ok(tweaks::read(Some(&dir)))
    })
    .await
}

/// Toggles the read-only protection and applies it to the current Engine.ini at once.
#[tauri::command]
async fn set_engine_ini_protection(core: State<'_, AppCore>, protect: bool) -> Res<tweaks::TweakState> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::set_readonly(&dir.join("Engine.ini"), protect)?;
        c.db.settings.protect_engine_ini = protect;
        c.save()?;
        Ok(tweaks::read(Some(&dir)))
    })
    .await
}

#[tauri::command]
async fn restore_tweaks(core: State<'_, AppCore>) -> Res<tweaks::TweakState> {
    with_core(&core, |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::restore(&dir)?;
        Ok(tweaks::read(Some(&dir)))
    })
    .await
}

#[tauri::command]
async fn export_engine_ini(core: State<'_, AppCore>, path: String) -> Res<()> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::export(&dir, Path::new(&path))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportOutcome {
    entries: usize,
    state: tweaks::TweakState,
}

#[tauri::command]
async fn import_engine_ini(core: State<'_, AppCore>, path: String, replace: bool) -> Res<ImportOutcome> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Config folder unknown", "Папка конфигурации неизвестна")))?;
        let entries = tweaks::import(&dir, Path::new(&path), replace, c.db.settings.protect_engine_ini)?;
        Ok(ImportOutcome { entries, state: tweaks::read(Some(&dir)) })
    })
    .await
}

// ---------------------------------------------------------------- nexus

fn api_key(core: &AppCore) -> Result<String> {
    core.lock().db.settings.nexus_api_key.clone().filter(|k| !k.trim().is_empty()).ok_or_else(|| {
        anyhow!(tr!("No Nexus API key set (Settings → Nexus Mods).", "Не задан API-ключ Nexus (Настройки → Nexus Mods)."))
    })
}

#[tauri::command]
async fn nexus_login(core: State<'_, AppCore>, key: String) -> Res<StateView> {
    let client = nexus::Client::new(&key).map_err(|e| format!("{e:#}"))?;
    let user = client.validate().await.map_err(|e| format!("{e:#}"))?;
    with_core(&core, move |c| {
        c.db.settings.nexus_api_key = Some(key.trim().to_string());
        c.nexus_user = Some(user);
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn nexus_logout(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, |c| {
        c.db.settings.nexus_api_key = None;
        c.nexus_user = None;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

fn update_available(
    latest_version: Option<&str>,
    current_version: Option<&str>,
    latest_file: Option<u64>,
    current_file: Option<u64>,
) -> bool {
    match (latest_version, current_version) {
        (Some(latest), Some(current)) => util::version_is_newer(latest, current),
        _ => match (latest_file, current_file) {
            (Some(latest), Some(current)) => latest > current,
            _ => false,
        },
    }
}

async fn check_updates_inner(core: &AppCore, only: Option<&str>) -> Result<usize> {
    let key = api_key(core)?;
    let client = nexus::Client::new(&key)?;
    if core.lock().nexus_user.is_none() {
        let user = client.validate().await?;
        core.lock().nexus_user = Some(user);
    }
    let targets: Vec<(String, NexusRef, Option<String>)> = core
        .lock()
        .db
        .mods
        .iter()
        .filter(|m| only.is_none_or(|id| m.id == id))
        .filter_map(|m| m.nexus.clone().map(|n| (m.id.clone(), n, m.version.clone())))
        .collect();
    let mut found = 0;
    for (id, nref, version) in targets {
        let info = match client.mod_info(&nref.game_domain, nref.mod_id).await {
            Ok(i) => i,
            Err(_) => continue,
        };
        let files = client.files(&nref.game_domain, nref.mod_id).await.ok();
        let current_version = version.as_deref();
        let mut latest_version = info.version.clone();
        let mut latest_file = None;
        if let (Some(fid), Some(list)) = (nref.file_id, files.as_ref()) {
            if let Some(newest) = nexus::newest_file(list, fid) {
                if let Some(file) = list.files.iter().find(|f| f.file_id == newest) {
                    let newer_file = newest > fid;
                    let newer_version = match (&file.version, current_version) {
                        (Some(latest), Some(current)) => util::version_is_newer(latest, current),
                        _ => false,
                    };
                    // Ignore stale or reversed update chains, e.g. an installed
                    // v3.0.9 file whose chain points to an older v3.0.2 file.
                    if newer_file || newer_version {
                        latest_file = Some(newest);
                        if file.version.is_some() {
                            latest_version = file.version.clone();
                        }
                    }
                }
            }
        }
        let available = update_available(latest_version.as_deref(), current_version, latest_file, nref.file_id);
        let update = UpdateInfo {
            available,
            latest_version,
            latest_file_id: latest_file,
            checked_at: now(),
        };
        if update.available {
            found += 1;
        }
        let mut c = core.lock();
        if let Some(m) = c.db.find_mod_mut(&id) {
            m.update = Some(update);
            if m.picture_url.is_none() {
                m.picture_url = info.picture_url.clone();
            }
            if m.summary.is_none() {
                m.summary = info.summary.clone();
            }
            if m.author.is_none() {
                m.author = info.author.clone();
            }
        }
    }
    core.lock().save()?;
    Ok(found)
}

#[tauri::command]
async fn check_updates(core: State<'_, AppCore>, id: Option<String>) -> Res<StateView> {
    let app = core.inner().clone();
    check_updates_inner(&app, id.as_deref()).await.map_err(|e| format!("{e:#}"))?;
    with_core(&core, |c| Ok(c.state_view())).await
}

#[tauri::command]
async fn nexus_update_mod(app: AppHandle, core: State<'_, AppCore>, id: String) -> Res<()> {
    let entry = core.lock().db.find_mod(&id).cloned().ok_or_else(|| tr!("Mod not found", "Мод не найден"))?;
    let nref = entry.nexus.clone().ok_or_else(|| tr!("Mod is not linked to Nexus", "Мод не связан с Nexus"))?;
    let premium = core.lock().nexus_user.as_ref().map(|u| u.is_premium).unwrap_or(false);
    let file_id = entry.update.as_ref().and_then(|u| u.latest_file_id);
    let url = format!("https://www.nexusmods.com/{}/mods/{}?tab=files", nref.game_domain, nref.mod_id);
    match (premium, file_id) {
        (true, Some(fid)) => {
            let link = nexus::NxmLink { game: nref.game_domain, mod_id: nref.mod_id, file_id: fid, key: None, expires: None };
            start_download(app, core.inner().clone(), link, Some(id));
            Ok(())
        }
        _ => {
            // Free accounts must use "Mod Manager Download" on the website.
            util::open_external(&url).map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
async fn handle_nxm(app: AppHandle, core: State<'_, AppCore>, url: String) -> Res<()> {
    let link = nexus::parse_nxm(&url).map_err(|e| format!("{e:#}"))?;
    if link.game != game::NEXUS_DOMAIN {
        return Err(tr!("This link belongs to another game ({}).", "Эта ссылка относится к другой игре ({}).", link.game));
    }
    start_download(app, core.inner().clone(), link, None);
    Ok(())
}

fn start_download(app: AppHandle, core: AppCore, link: nexus::NxmLink, replace: Option<String>) {
    tauri::async_runtime::spawn(async move {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let result = download_task(&app, &core, &id, link, replace).await;
        if let Err(e) = result {
            let msg = format!("{e:#}");
            {
                let mut list = core.downloads.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(d) = list.iter_mut().find(|d| d.id == id) {
                    d.state = "failed".into();
                    d.error = Some(msg.clone());
                }
            }
            emit_downloads(&app, &core);
            save_downloads(&core);
            notice(&app, "error", tr!("Download failed: {msg}", "Ошибка загрузки: {msg}", msg = msg));
        }
    });
}

async fn download_task(app: &AppHandle, core: &AppCore, id: &str, link: nexus::NxmLink, replace: Option<String>) -> Result<()> {
    let key = api_key(core)?;
    let client = nexus::Client::new(&key)?;
    let game = link.game.clone();
    let info = client.mod_info(&game, link.mod_id).await.ok();
    let file = client.file_info(&game, link.mod_id, link.file_id).await.ok();
    let url = client.download_url(&game, link.mod_id, link.file_id, link.key.as_deref(), link.expires.as_deref()).await?;
    let file_name = file
        .as_ref()
        .and_then(|f| f.file_name.clone())
        .or_else(|| nexus::file_name_from_url(&url))
        .unwrap_or_else(|| format!("{}-{}.zip", link.mod_id, link.file_id));
    let file_name: String = file_name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    std::fs::create_dir_all(&core.paths.downloads)?;
    let dest = core.paths.downloads.join(&file_name);

    // An existing mod from the same Nexus page whose update points at this file gets replaced.
    let replace = replace.or_else(|| {
        let c = core.lock();
        c.db.mods
            .iter()
            .find(|m| {
                m.nexus.as_ref().map(|n| n.mod_id == link.mod_id).unwrap_or(false)
                    && (m.update.as_ref().and_then(|u| u.latest_file_id) == Some(link.file_id)
                        || m.nexus.as_ref().and_then(|n| n.file_id) == Some(link.file_id))
            })
            .map(|m| m.id.clone())
    });
    let meta = InstallMetaSer {
        name: info.as_ref().and_then(|i| i.name.clone()),
        version: file.as_ref().and_then(|f| f.version.clone()).or(info.as_ref().and_then(|i| i.version.clone())),
        author: info.as_ref().and_then(|i| i.author.clone()),
        summary: info.as_ref().and_then(|i| i.summary.clone()),
        picture_url: info.as_ref().and_then(|i| i.picture_url.clone()),
        nexus: Some(NexusRef { game_domain: game.clone(), mod_id: link.mod_id, file_id: Some(link.file_id) }),
    };
    {
        let mut list = core.downloads.lock().unwrap_or_else(|p| p.into_inner());
        list.retain(|d| !(d.file_id == link.file_id && d.state != "running"));
        list.insert(0, Download {
            id: id.into(),
            file_name: file_name.clone(),
            mod_id: link.mod_id,
            file_id: link.file_id,
            mod_name: meta.name.clone(),
            version: meta.version.clone(),
            received: 0,
            total: file.as_ref().and_then(|f| f.size_kb).map(|k| k * 1024),
            state: "running".into(),
            error: None,
            path: dest.to_string_lossy().into_owned(),
            started_at: now(),
            meta: Some(meta.clone()),
            replace: replace.clone(),
        });
    }
    emit_downloads(app, core);
    save_downloads(core);
    notice(app, "info", tr!("Download started: {}", "Загрузка начата: {}", meta.name.clone().unwrap_or(file_name.clone())));

    client
        .download(&url, &dest, |received, total| {
            {
                let mut list = core.downloads.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(d) = list.iter_mut().find(|d| d.id == id) {
                    d.received = received;
                    if total.is_some() {
                        d.total = total;
                    }
                }
            }
            emit_downloads(app, core);
        })
        .await?;
    set_download_state(core, id, "done", None);
    emit_downloads(app, core);

    if core.lock().db.settings.auto_install_downloads {
        install_download_inner(app, core, id).await?;
    }
    Ok(())
}

fn set_download_state(core: &AppCore, id: &str, state: &str, error: Option<String>) {
    {
        let mut list = core.downloads.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(d) = list.iter_mut().find(|d| d.id == id) {
            d.state = state.into();
            d.error = error;
        }
    }
    save_downloads(core);
}

async fn install_download_inner(app: &AppHandle, core: &AppCore, id: &str) -> Result<()> {
    let d = core
        .downloads
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .find(|d| d.id == id)
        .cloned()
        .ok_or_else(|| anyhow!(tr!("Download not found", "Загрузка не найдена")))?;
    let c2 = core.clone();
    let meta: InstallMeta = d.meta.clone().map(Into::into).unwrap_or_default();
    let path = PathBuf::from(&d.path);
    let replace = d.replace.clone();
    let entry = tauri::async_runtime::spawn_blocking(move || install_one(&c2, &path, meta, replace, true))
        .await
        .map_err(|e| anyhow!("{e}"))??;
    if let Some(m) = core.lock().db.find_mod_mut(&entry.id) {
        m.update = None;
    }
    core.lock().save()?;
    set_download_state(core, id, "installed", None);
    emit_downloads(app, core);
    let _ = app.emit("state-changed", ());
    emit_needs_setup(app, &entry);
    let msg = if d.replace.is_some() {
        tr!("{} updated", "{} обновлено", entry.name)
    } else {
        tr!("{} installed", "{} установлено", entry.name)
    };
    notice(app, "success", msg);
    Ok(())
}

#[tauri::command]
async fn get_downloads(core: State<'_, AppCore>) -> Res<Vec<Download>> {
    Ok(core.downloads.lock().unwrap_or_else(|p| p.into_inner()).clone())
}

#[tauri::command]
async fn install_download(app: AppHandle, core: State<'_, AppCore>, id: String) -> Res<()> {
    install_download_inner(&app, core.inner(), &id).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn remove_download(app: AppHandle, core: State<'_, AppCore>, id: String, delete_file: bool) -> Res<()> {
    let removed = {
        let mut list = core.downloads.lock().unwrap_or_else(|p| p.into_inner());
        let pos = list.iter().position(|d| d.id == id && d.state != "running");
        pos.map(|i| list.remove(i))
    };
    if let (Some(d), true) = (removed, delete_file) {
        let _ = std::fs::remove_file(&d.path);
    }
    emit_downloads(&app, core.inner());
    save_downloads(core.inner());
    Ok(())
}

#[tauri::command]
async fn set_tool_enabled(core: State<'_, AppCore>, tool: String, enabled: bool) -> Res<StateView> {
    with_core(&core, move |c| {
        let tools = c.tools();
        let id = match tool.as_str() {
            "mcm" => tools.mcm.mod_id,
            _ => None,
        }
        .ok_or_else(|| anyhow!(tr!("Not installed", "Не установлено")))?;
        for entry in &mut c.profile.entries {
            if let ProfileEntry::Mod { id: entry_id, enabled: entry_enabled } = entry {
                if entry_id == &id {
                    *entry_enabled = enabled;
                }
            }
        }
        c.save_active_profile()?;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

// ---------------------------------------------------------------- MCM / SaveGame settings

fn checked_save_path(path: &str) -> Result<PathBuf> {
    let dir = gvas::save_dir().ok_or_else(|| anyhow!(tr!("SaveGames folder unknown", "Папка SaveGames неизвестна")))?.canonicalize()?;
    let p = PathBuf::from(path).canonicalize().context(tr!("File not found", "Файл не найден"))?;
    if !p.starts_with(&dir) || util::ext_lower(path) != "sav" {
        bail!(tr!("Only .sav files in the SaveGames folder can be edited", "Можно редактировать только .sav-файлы в папке SaveGames"));
    }
    Ok(p)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveList {
    dir: Option<String>,
    files: Vec<gvas::SaveFileInfo>,
}

#[tauri::command]
async fn list_saves() -> Res<SaveList> {
    Ok(SaveList { dir: gvas::save_dir().map(|d| d.to_string_lossy().into_owned()), files: gvas::list() })
}

#[tauri::command]
async fn read_save(path: String) -> Res<gvas::SaveView> {
    tauri::async_runtime::spawn_blocking(move || -> Result<gvas::SaveView> { Ok(gvas::view(&gvas::load(&checked_save_path(&path)?)?)) })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn write_save(path: String, edits: Vec<gvas::Edit>) -> Res<gvas::SaveView> {
    tauri::async_runtime::spawn_blocking(move || -> Result<gvas::SaveView> {
        if game::is_running() {
            bail!(tr!("Please close the game first – it would overwrite the settings when it exits.", "Сначала закройте игру — иначе она перезапишет настройки при выходе."));
        }
        let p = checked_save_path(&path)?;
        gvas::apply_edits(&p, &edits)?;
        Ok(gvas::view(&gvas::load(&p)?))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn restore_save(path: String) -> Res<gvas::SaveView> {
    tauri::async_runtime::spawn_blocking(move || -> Result<gvas::SaveView> {
        let p = checked_save_path(&path)?;
        gvas::restore_backup(&p)?;
        Ok(gvas::view(&gvas::load(&p)?))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

// ---------------------------------------------------------------- key bindings

fn collect_keybinds(c: &Core) -> Result<Vec<keybinds::Binding>> {
    let mut out = keybinds::game_defaults();
    let library = c.mods_dir();
    for profile_entry in &c.profile.entries {
        let ProfileEntry::Mod { id, enabled } = profile_entry else {
            continue;
        };
        let Some(entry) = c.db.find_mod(id) else { continue };
        let files_dir = library::mod_content_dir(&library, id);
        for f in plan::resolve_mod_files(&files_dir, entry, false) {
            let ext = util::ext_lower(&f.logical);
            if !matches!(ext.as_str(), "lua" | "ini" | "cfg" | "txt" | "json" | "toml") || util::file_meta(&f.src).0 > 1_000_000 {
                continue;
            }
            // UE4SS's own bundled mods are not interesting here.
            if entry.name.eq_ignore_ascii_case("ue4ss") && !f.logical.to_lowercase().contains("keybinds") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&f.src) {
                let rel = util::rel_path(&files_dir, &f.src);
                keybinds::scan_file(&text, &rel, id, &entry.name, *enabled, &mut out);
            }
        }
    }
    // Keys stored in MCM's settings save and other editable Unreal saves.
    for save in gvas::list() {
        if let Ok(json) = gvas::load(Path::new(&save.path)) {
            for leaf in gvas::view(&json).leaves.into_iter().filter(|l| l.kind == "key") {
                out.push(keybinds::Binding {
                    id: format!("mcm:{}", leaf.pointer),
                    source: "mcm".into(),
                    mod_id: None,
                    mod_name: leaf.path.iter().find(|p| !p.starts_with('#') && p.len() > 2).cloned().unwrap_or_else(|| "MCM".into()),
                    enabled: true,
                    file: Some(save.path.clone()),
                    line: 0,
                    action: leaf.label.clone(),
                    key: leaf.value.as_str().unwrap_or("").to_string(),
                    modifiers: Vec::new(),
                    style: leaf.pointer.clone(),
                    editable: true,
                });
            }
        }
    }
    Ok(out)
}

#[tauri::command]
async fn get_keybinds(core: State<'_, AppCore>) -> Res<Vec<keybinds::Binding>> {
    with_core(&core, |c| collect_keybinds(c)).await
}

#[tauri::command]
async fn rebind_key(core: State<'_, AppCore>, binding: keybinds::Binding, key: String, modifiers: Vec<String>) -> Res<Vec<keybinds::Binding>> {
    with_core(&core, move |c| {
        if binding.source == "mcm" {
            if game::is_running() {
                bail!(tr!("Please close the game before changing MCM keys.", "Закройте игру перед изменением клавиш MCM."));
            }
            let p = checked_save_path(binding.file.as_deref().unwrap_or(""))?;
            gvas::apply_edits(&p, &[gvas::Edit { pointer: binding.style.clone(), value: serde_json::Value::String(key) }])?;
        } else {
            let id = binding.mod_id.as_deref().ok_or_else(|| anyhow!(tr!("Not editable", "Недоступно для редактирования")))?;
            let rel = binding.file.as_deref().ok_or_else(|| anyhow!(tr!("Not editable", "Недоступно для редактирования")))?;
            let p = safe_mod_path(c, id, rel)?;
            keybinds::rebind(&p, &binding, &key, &modifiers)?;
        }
        collect_keybinds(c)
    })
    .await
}

// ---------------------------------------------------------------- setup

fn data_dir(app: &AppHandle) -> PathBuf {
    // Portable mode: a `portable.txt` next to the program (or the AppImage on Linux)
    // keeps all data beside it.
    let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    if let Some(dir) = program.as_deref().and_then(Path::parent) {
        if dir.join("portable.txt").exists() {
            // Older builds used a German folder name.
            let legacy = dir.join("S2MM-Daten");
            return if legacy.is_dir() { legacy } else { dir.join("S2MM-Data") };
        }
    }
    app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("S2MM-Daten"))
}

fn forward_nxm(app: &AppHandle, args: &[String]) {
    if let Some(url) = args.iter().find(|a| a.to_lowercase().starts_with("nxm://")) {
        if !nexus::ENABLED {
            notice(app, "error", tr!("Nexus Mods integration is disabled in this version.", "Интеграция с Nexus Mods отключена в этой версии."));
            return;
        }
        let core = app.state::<AppCore>().inner().clone();
        match nexus::parse_nxm(url) {
            Ok(link) if link.game == game::NEXUS_DOMAIN => start_download(app.clone(), core, link, None),
            Ok(link) => notice(app, "error", tr!("This link belongs to another game ({}).", "Эта ссылка относится к другой игре ({}).", link.game)),
            Err(e) => notice(app, "error", format!("{e:#}")),
        }
    }
}

pub(crate) fn portable_data_dir() -> PathBuf {
    let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    if let Some(dir) = program.as_deref().and_then(Path::parent) {
        if dir.join("portable.txt").exists() {
            let legacy = dir.join("S2MM-Daten");
            return if legacy.is_dir() { legacy } else { dir.join("S2MM-Data") };
        }
    }
    if let Some(path) = std::env::var_os("S2MM_DATA") {
        return PathBuf::from(path);
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("de.s2mm.stalker2modmanager");
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("de.s2mm.stalker2modmanager");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/de.s2mm.stalker2modmanager");
    }
    PathBuf::from("S2MM-Daten")
}

fn load_headless_core(read_only: bool) -> Result<Core> {
    let paths = Arc::new(Paths::new(portable_data_dir()));
    let (mut db, warnings, profile) = if read_only {
        let (db, profile, warnings) = persistence::load_read_only(&paths.data, &paths.mods)?;
        (db, warnings, Some(profile))
    } else {
        std::fs::create_dir_all(&paths.data)?;
        let (db, warnings) = persistence::load(&paths.data, &paths.mods)?;
        (db, warnings, None)
    };
    db.normalize();
    if db.settings.language != "auto" {
        i18n::set(&db.settings.language);
    }
    let mut core = Core {
        paths,
        db,
        profile: profile.unwrap_or_default(),
        cache: PakCache::default(),
        nexus_user: None,
        recovery_warnings: warnings,
        downloads: Default::default(),
    };
    if !read_only {
        core.load_active_profile()?;
    }
    Ok(core)
}

pub fn is_cli_invocation() -> bool {
    matches!(
        std::env::args().nth(1).as_deref(),
        Some("state" | "plan" | "apply" | "verify" | "doctor" | "overwrite" | "staging" | "mod" | "profile" | "vfs" | "launch" | "help" | "--help" | "-h")
    )
}

fn cli_usage() {
    println!(
        "S2MM headless CLI\n\
         \n\
         Usage:\n\
           s2mm state [--json]\n\
           s2mm plan [--json] [--mod <id>] [--limit <n>]\n\
           s2mm doctor [--json]\n\
           s2mm overwrite list\n\
           s2mm overwrite import <game-relative path...>\n\
           s2mm overwrite sync <mod-id> [--path <overwrite path>]\n\
           s2mm overwrite create-mod <name>\n\
           s2mm overwrite clear\n\
           s2mm mod list\n\
           s2mm mod enable <mod-id>\n\
           s2mm mod disable <mod-id>\n\
           s2mm profile list [--json]\n\
           s2mm profile import <lutris-id> [--json]\n\
           s2mm profile show [--json]\n\
           s2mm vfs farm [--json]\n\
           s2mm vfs launch [--dry-run]\n\
           s2mm vfs run [--dry-run] -- <program> [args...]\n\
           s2mm launch --dry-run\n\
           s2mm vfs session [--json]\n\
           s2mm vfs finish [--json]\n\
         \n\
         S2MM_DATA overrides the data directory.\n"
    );
}

const VFS_RUN_USAGE: &str = "usage: s2mm vfs run [--dry-run] -- <program> [args...]";

fn parse_vfs_run(args: &[String]) -> Result<(bool, Vec<String>)> {
    let mut dry_run = false;
    let mut index = 2;
    loop {
        match args.get(index).map(String::as_str) {
            Some("--dry-run") if !dry_run => {
                dry_run = true;
                index += 1;
            }
            Some("--") => {
                index += 1;
                break;
            }
            _ => bail!("{VFS_RUN_USAGE}"),
        }
    }
    let argv: Vec<String> = args[index..].to_vec();
    if argv.is_empty() {
        bail!("{VFS_RUN_USAGE}");
    }
    Ok((dry_run, argv))
}

fn cli_vfs_run_spec(core: &Core, game: &GameInfo, argv: Vec<String>) -> Result<launcher::LaunchSpec> {
    let cwd = std::env::current_dir().context("read the current directory")?;
    let layer = staging::farm::layers_root(&core.paths.data).join("merged");
    let aliases = core
        .db
        .settings
        .game_profile
        .as_ref()
        .map(|profile| vfs::shim::aliases(Path::new(&profile.prefix), &game.root()).join("|"))
        .unwrap_or_default();
    let mut env = BTreeMap::new();
    env.insert(
        "LD_PRELOAD".into(),
        vfs::shim::shim_path(&core.paths.data).to_string_lossy().into_owned(),
    );
    env.insert("S2MM_VFS_ROOT".into(), game.path.clone());
    env.insert(
        "S2MM_VFS_UPPER".into(),
        core.paths.overwrite.to_string_lossy().into_owned(),
    );
    env.insert("S2MM_VFS_LAYER".into(), layer.to_string_lossy().into_owned());
    env.insert("S2MM_VFS_UPPER_ROOTS".into(), roots::env_mapping());
    env.insert("S2MM_VFS_ALIAS".into(), aliases);
    Ok(launcher::LaunchSpec { argv, cwd, env, removed_env: Vec::new() })
}

static VFS_RUN_CHILD_PGID: AtomicI32 = AtomicI32::new(0);
static VFS_RUN_SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn forward_vfs_run_signal(signal: libc::c_int) {
    unsafe {
        let errno = libc::__errno_location();
        let saved = *errno;
        VFS_RUN_SIGNAL.store(signal, Ordering::SeqCst);
        let pgid = VFS_RUN_CHILD_PGID.load(Ordering::SeqCst);
        if pgid > 0 {
            libc::kill(-pgid, signal);
        }
        *errno = saved;
    }
}

struct VfsRunSignalGuard {
    old_int: libc::sigaction,
    old_term: libc::sigaction,
}

impl VfsRunSignalGuard {
    fn install() -> Result<Self> {
        VFS_RUN_CHILD_PGID.store(0, Ordering::SeqCst);
        VFS_RUN_SIGNAL.store(0, Ordering::SeqCst);
        let handler: extern "C" fn(libc::c_int) = forward_vfs_run_signal;
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = handler as usize;
        unsafe { libc::sigemptyset(&mut action.sa_mask) };
        action.sa_flags = libc::SA_RESTART;
        let mut old_int: libc::sigaction = unsafe { std::mem::zeroed() };
        let mut old_term: libc::sigaction = unsafe { std::mem::zeroed() };
        if unsafe { libc::sigaction(libc::SIGINT, &action, &mut old_int) } != 0 {
            return Err(std::io::Error::last_os_error()).context("install SIGINT handler");
        }
        if unsafe { libc::sigaction(libc::SIGTERM, &action, &mut old_term) } != 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                libc::sigaction(libc::SIGINT, &old_int, std::ptr::null_mut());
            }
            return Err(error).context("install SIGTERM handler");
        }
        Ok(Self { old_int, old_term })
    }
}

impl Drop for VfsRunSignalGuard {
    fn drop(&mut self) {
        VFS_RUN_CHILD_PGID.store(0, Ordering::SeqCst);
        unsafe {
            libc::sigaction(libc::SIGINT, &self.old_int, std::ptr::null_mut());
            libc::sigaction(libc::SIGTERM, &self.old_term, std::ptr::null_mut());
        }
    }
}

struct VfsRunGate {
    read_fd: libc::c_int,
    write_fd: libc::c_int,
}

impl VfsRunGate {
    fn new() -> Result<Self> {
        let mut fds = [-1; 2];
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Err(std::io::Error::last_os_error()).context("create VFS run gate pipe");
        }
        Ok(Self { read_fd: fds[0], write_fd: fds[1] })
    }

    fn child_read_fd(&self) -> libc::c_int {
        self.read_fd
    }

    fn close_read_end(&mut self) {
        if self.read_fd >= 0 {
            unsafe {
                libc::close(self.read_fd);
            }
            self.read_fd = -1;
        }
    }

    fn release(&mut self) {
        self.close_read_end();
        if self.write_fd >= 0 {
            let fd = self.write_fd;
            self.write_fd = -1;
            let go = b"g\n";
            unsafe {
                let _ = libc::write(fd, go.as_ptr() as *const libc::c_void, go.len());
                libc::close(fd);
            }
        }
    }
}

impl Drop for VfsRunGate {
    fn drop(&mut self) {
        self.close_read_end();
        if self.write_fd >= 0 {
            unsafe {
                libc::close(self.write_fd);
            }
        }
    }
}

fn bind_vfs_run_wrapper_command(
    spec: &launcher::LaunchSpec,
    gate: &VfsRunGate,
) -> std::process::Command {
    use std::os::unix::process::CommandExt;
    let read_fd = gate.child_read_fd();
    let script = format!("IFS= read -r _ <&{read_fd} || exit 125\nexec \"$@\" {read_fd}<&-");
    let mut command = util::external_command("/bin/sh");
    command
        .arg("-c")
        .arg(script)
        .arg("sh")
        .args(&spec.argv)
        .current_dir(&spec.cwd)
        .envs(&spec.env)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .process_group(0);
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(read_fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

struct VfsRunTerminalGuard {
    fd: libc::c_int,
    original_pgrp: libc::pid_t,
}

fn with_sigttou_blocked<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let mut blocked: libc::sigset_t = std::mem::zeroed();
        let mut previous: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut blocked);
        libc::sigaddset(&mut blocked, libc::SIGTTOU);
        libc::sigprocmask(libc::SIG_BLOCK, &blocked, &mut previous);
        let result = f();
        libc::sigprocmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut());
        result
    }
}

impl VfsRunTerminalGuard {
    fn hand_off(child_pgid: libc::pid_t) -> Result<Option<Self>> {
        let fd = libc::STDIN_FILENO;
        unsafe {
            if libc::isatty(fd) != 1 {
                return Ok(None);
            }
            let terminal_session = libc::tcgetsid(fd);
            if terminal_session < 0 || terminal_session != libc::getsid(0) {
                return Ok(None);
            }
            let original_pgrp = libc::tcgetpgrp(fd);
            if original_pgrp < 0 || original_pgrp != libc::getpgrp() {
                return Ok(None);
            }
            let handed = with_sigttou_blocked(|| libc::tcsetpgrp(fd, child_pgid));
            if handed != 0 {
                return Err(std::io::Error::last_os_error())
                    .context("hand the terminal to the VFS run process");
            }
            Ok(Some(Self { fd, original_pgrp }))
        }
    }
}

impl Drop for VfsRunTerminalGuard {
    fn drop(&mut self) {
        with_sigttou_blocked(|| unsafe {
            libc::tcsetpgrp(self.fd, self.original_pgrp);
        });
    }
}

fn kill_and_reap_vfs_run_child(child_pid: libc::pid_t, child_pgid: libc::pid_t) {
    unsafe {
        libc::kill(-child_pgid, libc::SIGKILL);
    }
    loop {
        let mut status: libc::c_int = 0;
        if unsafe { libc::waitpid(child_pid, &mut status, 0) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
        {
            continue;
        }
        return;
    }
}

fn wait_vfs_run_child(
    program: &str,
    child_pid: libc::pid_t,
    child_pgid: libc::pid_t,
    terminal: &mut Option<VfsRunTerminalGuard>,
) -> Result<ExitStatus> {
    use std::os::unix::process::ExitStatusExt;
    loop {
        let mut status: libc::c_int = 0;
        let waited = unsafe { libc::waitpid(child_pid, &mut status, libc::WUNTRACED) };
        if waited == -1 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            kill_and_reap_vfs_run_child(child_pid, child_pgid);
            return Err(error).with_context(|| format!("Could not wait for {program}"));
        }
        if waited == 0 {
            continue;
        }
        if libc::WIFSTOPPED(status) {
            drop(terminal.take());
            unsafe {
                libc::raise(libc::SIGTSTP);
            }
            match VfsRunTerminalGuard::hand_off(child_pgid) {
                Ok(guard) => *terminal = guard,
                Err(error) => {
                    kill_and_reap_vfs_run_child(child_pid, child_pgid);
                    return Err(error);
                }
            }
            if unsafe { libc::kill(-child_pgid, libc::SIGCONT) } != 0 {
                let error = std::io::Error::last_os_error();
                if error.raw_os_error() != Some(libc::ESRCH) {
                    kill_and_reap_vfs_run_child(child_pid, child_pgid);
                    return Err(error).with_context(|| format!("Could not continue {program}"));
                }
            }
            continue;
        }
        if libc::WIFEXITED(status) || libc::WIFSIGNALED(status) {
            return Ok(ExitStatus::from_raw(status));
        }
    }
}

fn run_vfs_command(core: &mut Core, game: &GameInfo, spec: &launcher::LaunchSpec) -> Result<()> {
    let staging = staging::state::Staging::new(&core.paths.data, &core.paths.overwrite);
    let operation = staging.lock_operation()?;
    staging.ensure_run_stopped()?;
    vfs::shim::ensure_shim(&core.paths.data)?;
    let signals = VfsRunSignalGuard::install()?;
    begin_vfs_run(core, game, &staging)?;
    let watched = match std::fs::File::open(&staging.paths.lock) {
        Ok(file) => file,
        Err(error) => return Err(finish_failed_vfs_run(game, &staging, error.into())),
    };
    let execution = (|| -> Result<ExitStatus> {
        staging
            .record_session(
                staging::state::RunKind::Tool,
                None,
                Some("s2mm vfs run".into()),
                None,
            )
            .context("record the VFS run state")?;
        let mut gate = VfsRunGate::new()?;
        let mut command = bind_vfs_run_wrapper_command(spec, &gate);
        let mut child = command
            .spawn()
            .with_context(|| format!("Could not start {}", spec.argv[0]))?;
        gate.close_read_end();
        let child_pid = child.id() as libc::pid_t;
        let pgid = child_pid;
        if let Err(error) = staging.record_session(
            staging::state::RunKind::Tool,
            None,
            Some("s2mm vfs run".into()),
            Some(child.id()),
        ) {
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
            let _ = child.wait();
            return Err(error.context("record the VFS run process"));
        }
        VFS_RUN_CHILD_PGID.store(pgid, Ordering::SeqCst);
        let pending = VFS_RUN_SIGNAL.load(Ordering::SeqCst);
        if pending > 0 {
            unsafe {
                libc::kill(-pgid, pending);
            }
        }
        let mut terminal = match VfsRunTerminalGuard::hand_off(pgid) {
            Ok(guard) => guard,
            Err(error) => {
                unsafe {
                    libc::kill(-pgid, libc::SIGKILL);
                }
                let _ = child.wait();
                VFS_RUN_CHILD_PGID.store(0, Ordering::SeqCst);
                return Err(error);
            }
        };
        gate.release();
        let result = wait_vfs_run_child(&spec.argv[0], child_pid, pgid, &mut terminal);
        VFS_RUN_CHILD_PGID.store(0, Ordering::SeqCst);
        drop(terminal);
        result
    })();
    let cleanup = (|| -> Result<()> {
        staging.finish_watched_run_locked(&game.root(), &watched)?;
        Ok(())
    })();
    let interrupted_signal = VFS_RUN_SIGNAL.load(Ordering::SeqCst);
    drop(signals);
    drop(operation);
    let status = match (execution, cleanup) {
        (Ok(status), Ok(())) => status,
        (Err(error), Ok(())) => return Err(error),
        (Ok(_), Err(error)) => return Err(error),
        (Err(error), Err(cleanup_error)) => {
            return Err(error.context(format!("VFS cleanup also failed: {cleanup_error:#}")));
        }
    };
    if !status.success() || interrupted_signal > 0 {
        use std::os::unix::process::ExitStatusExt;
        let code = if interrupted_signal > 0 && status.success() {
            128 + interrupted_signal
        } else {
            status
                .code()
                .unwrap_or_else(|| status.signal().map(|signal| 128 + signal).unwrap_or(1))
        };
        std::process::exit(code);
    }
    Ok(())
}

fn json_or<F>(json: bool, value: serde_json::Value, text: F)
where
    F: FnOnce(),
{
    if json {
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")));
    } else {
        text();
    }
}

pub fn run_cli() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    let json = args.iter().any(|a| a == "--json");
    match command {
        "help" | "--help" | "-h" => {
            cli_usage();
            return Ok(());
        }
        _ => {}
    }
    if matches!(command, "apply" | "verify" | "staging") {
        bail!(
            "`s2mm {command}` was removed: VFS is the only launch mode. Use `s2mm launch --dry-run` or `s2mm vfs finish`."
        );
    }

    let subcommand = args.get(1).map(String::as_str);
    let vfs_run = if matches!((command, subcommand), ("vfs", Some("run"))) {
        Some(parse_vfs_run(&args)?)
    } else {
        None
    };
    let launch_dry_run = matches!((command, subcommand), ("launch", Some("--dry-run")))
        || (matches!((command, subcommand), ("vfs", Some("launch"))) && args.iter().any(|arg| arg == "--dry-run"))
        || vfs_run.as_ref().is_some_and(|(dry_run, _)| *dry_run);
    let mut core = load_headless_core(launch_dry_run)?;
    if !launch_dry_run {
        let staging = staging::state::Staging::new(&core.paths.data, &core.paths.overwrite);
        prepare_cli_migration(&staging, &core.paths.overwrite)?;
    }
    match command {
        "state" => {
            let profile_name = core.db.active_profile.clone();
            let enabled = core
                .profile
                .entries
                .iter()
                .filter(|entry| matches!(entry, ProfileEntry::Mod { enabled: true, .. }))
                .count();
            let unmanaged = core.game().map(|g| unmanaged_files(&g).len()).unwrap_or(0);
            let value = serde_json::json!({
                "dataDir": core.paths.data,
                "game": core.db.settings.game_path,
                "platform": core.db.settings.platform,
                "profile": profile_name,
                "profileName": profile_name,
                "mods": core.db.mods.len(),
                "enabled": enabled,
                "unmanaged": unmanaged,
            });
            json_or(json, value, || {
                println!("data:      {}", core.paths.data.display());
                println!("game:      {}", core.db.settings.game_path.as_deref().unwrap_or("-"));
                println!("platform:  {:?}", core.db.settings.platform);
                println!("profile:   {profile_name}");
                println!("mods:      {} total, {} enabled", core.db.mods.len(), enabled);
                println!("unmanaged: {unmanaged}");
            });
        }
        "plan" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &core.profile, &g, &library, Some(&core.paths.overwrite));
            let mod_filter = args.iter().position(|a| a == "--mod").and_then(|i| args.get(i + 1)).cloned();
            let limit = args
                .iter()
                .position(|a| a == "--limit")
                .and_then(|i| args.get(i + 1))
                .and_then(|v| v.parse::<usize>().ok());
            let files: Vec<_> = plan
                .files
                .iter()
                .filter(|f| mod_filter.as_deref().map(|id| f.mod_id == id).unwrap_or(true))
                .take(limit.unwrap_or(usize::MAX))
                .collect();
            let obsolete: Vec<_> = plan
                .per_mod
                .iter()
                .filter(|(_, info)| info.fully_overwritten)
                .map(|(id, _)| id.clone())
                .collect();
            let value = serde_json::json!({
                "fingerprint": plan.fingerprint,
                "files": files.iter().map(|f| serde_json::json!({
                    "target": f.target,
                    "mod": f.mod_id,
                    "logical": f.logical,
                    "kind": format!("{:?}", f.kind),
                    "size": f.size,
                })).collect::<Vec<_>>(),
                "overrides": plan.overrides,
                "obsolete": obsolete,
                "perMod": plan.per_mod.iter().map(|(id, info)| (id.clone(), serde_json::json!({
                    "files": info.files,
                    "covered": info.covered,
                    "obsolete": info.fully_overwritten,
                }))).collect::<BTreeMap<_, _>>(),
            });
            json_or(json, value, || {
                println!("plan {} files, {} file overrides", plan.files.len(), plan.overrides.len());
                for f in &files {
                    println!("  {} <- {} [{}]", f.target, f.mod_id, format!("{:?}", f.kind));
                }
                if let Some(limit) = limit {
                    if plan.files.len() > limit {
                        println!("  ... {} more (use --limit)", plan.files.len() - limit);
                    }
                }
                if !obsolete.is_empty() {
                    println!("obsolete: {}", obsolete.join(", "));
                }
            });
        }
        "doctor" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &core.profile, &g, &library, Some(&core.paths.overwrite));
            let conflicts = plan::conflicts(&plan, &mut core.cache);
            let unmanaged = unmanaged_files(&g);
            let obsolete: Vec<_> = plan
                .per_mod
                .iter()
                .filter(|(_, info)| info.fully_overwritten)
                .map(|(id, _)| core.db.find_mod(id).map(|m| m.name.clone()).unwrap_or_else(|| id.clone()))
                .collect();
            let is_enabled = |id: &str| {
                core.profile.entries.iter().any(|entry| {
                    matches!(entry, ProfileEntry::Mod { id: enabled_id, enabled: true } if enabled_id == id)
                })
            };
            let s2mm = core.db.mods.iter().any(|m| m.name.starts_with("S2MM (Stalker 2 Mod Menu)") && is_enabled(&m.id));
            let mcm = core.db.mods.iter().any(|m| m.name == "Mod Configuration Menu" && is_enabled(&m.id));
            let mr_log = g.abs(&format!("{}/ue4ss/Mods/MagazinesRechamberedNative/MagazinesRechambered.log", g.binaries_dir));
            let mr_problems: Vec<String> = std::fs::read_to_string(&mr_log)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.contains("PROBLEM") || l.contains("safety switch"))
                .map(|l| l.to_string())
                .collect();
            let value = serde_json::json!({
                "game": g.path,
                "unmanaged": unmanaged,
                "conflicts": conflicts.pairs.len(),
                "conflictErrors": conflicts.errors.len(),
                "obsolete": obsolete,
                "s2mm": s2mm,
                "mcm": mcm,
                "mrProblems": mr_problems,
            });
            json_or(json, value, || {
                println!("game:        {}", g.path);
                println!("unmanaged:   {}", unmanaged.len());
                println!("conflicts:   {} ({} errors)", conflicts.pairs.len(), conflicts.errors.len());
                if !obsolete.is_empty() {
                    println!("obsolete:    {}", obsolete.join(", "));
                }
                if s2mm && mcm {
                    println!("warning:     S2MM 1.2 and MCM are both enabled; S2MM does not need MCM");
                }
                if s2mm {
                    println!("S2MM:        enabled");
                }
                if mcm {
                    println!("MCM:         enabled");
                }
                if !mr_problems.is_empty() {
                    println!("Magazines Rechambered log problems:");
                    for line in mr_problems.iter().take(10) {
                        println!("  {}", line);
                    }
                }
            });
        }
        "overwrite" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let files = core.overwrite_files();
                    json_or(json, serde_json::json!({ "files": files }), || {
                        println!("{} file(s) in Overwrite", files.len());
                        for f in files {
                            println!("  {f}");
                        }
                    });
                }
                "import" => {
                    let paths: Vec<String> = args.iter().skip(2).cloned().collect();
                    if paths.is_empty() {
                        bail!("usage: overwrite import <game-relative path...>");
                    }
                    let n = overwrite_import_impl(&mut core, &paths)?;
                    println!("imported {n} file(s) into Overwrite");
                }
                "sync" => {
                    let Some(mod_id) = args.get(2) else {
                        bail!("usage: overwrite sync <mod-id> [--path <overwrite path>]");
                    };
                    let only = args.iter().position(|a| a == "--path").and_then(|i| args.get(i + 1)).cloned();
                    let name = core.db.find_mod(mod_id).map(|m| m.name.clone()).unwrap_or_else(|| mod_id.clone());
                    let n = overwrite_sync_impl(&mut core, mod_id, only.as_deref())?;
                    println!("synced {n} file(s) into {name}");
                }
                "create-mod" => {
                    let Some(name) = args.get(2) else {
                        bail!("usage: overwrite create-mod <name>");
                    };
                    let id = overwrite_create_mod_impl(&mut core, name)?;
                    println!("created mod {id} from Overwrite");
                }
                "clear" => {
                    core.clear_overwrite()?;
                    println!("Overwrite cleared");
                }
                _ => bail!("unknown overwrite command: {sub}"),
            }
        }
        "mod" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let mut rows = Vec::new();
                    for entry in &core.profile.entries {
                        let ProfileEntry::Mod { id, enabled } = entry else {
                            continue;
                        };
                        if let Some(mod_entry) = core.db.find_mod(id) {
                            rows.push(serde_json::json!({
                                "id": mod_entry.id,
                                "name": mod_entry.name,
                                "enabled": enabled,
                            }));
                        }
                    }
                    json_or(json, serde_json::json!({ "mods": rows }), || {
                        for entry in &core.profile.entries {
                            let ProfileEntry::Mod { id, enabled } = entry else {
                                continue;
                            };
                            if let Some(mod_entry) = core.db.find_mod(id) {
                                println!(
                                    "{} {}",
                                    if *enabled { "+" } else { "-" },
                                    mod_entry.id
                                );
                            }
                        }
                    });
                }
                "enable" | "disable" => {
                    let Some(id) = args.get(2) else {
                        bail!("usage: mod enable|disable <mod-id>");
                    };
                    let enabled = sub == "enable";
                    let mut found = false;
                    for entry in &mut core.profile.entries {
                        if let ProfileEntry::Mod { id: entry_id, enabled: entry_enabled } = entry {
                            if entry_id == id {
                                *entry_enabled = enabled;
                                found = true;
                            }
                        }
                    }
                    if !found {
                        bail!("mod not in active profile: {id}");
                    }
                    core.save_active_profile()?;
                    core.save()?;
                    println!("{} {}", if enabled { "enabled" } else { "disabled" }, id);
                }
                _ => bail!("unknown mod command: {sub}"),
            }
        }
        "profile" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("show");
            match sub {
                "list" => {
                    let root = core.game().map(|game| game.root());
                    let discovery = lutris::discover(root.as_deref())?;
                    let rows: Vec<serde_json::Value> = discovery
                        .games
                        .iter()
                        .map(|game| {
                            serde_json::json!({
                                "id": game.id,
                                "name": game.name,
                                "runner": game.runner,
                                "directory": game.directory,
                                "matched": discovery.matched_id == Some(game.id),
                            })
                        })
                        .collect();
                    json_or(json, serde_json::json!({ "games": rows, "matchedId": discovery.matched_id }), || {
                        for game in &discovery.games {
                            println!(
                                "{} {:>9}  {}  [{}]{}",
                                if discovery.matched_id == Some(game.id) { "*" } else { " " },
                                game.id,
                                game.name,
                                game.runner,
                                game.directory.as_deref().map(|dir| format!("  {dir}")).unwrap_or_default()
                            );
                        }
                    });
                }
                "import" => {
                    let Some(id) = args.get(2).and_then(|value| value.parse::<u64>().ok()) else {
                        bail!("usage: profile import <lutris-id>");
                    };
                    let profile = lutris::import_profile(id, now())?;
                    let proton = lutris::profile_proton_ready(&profile);
                    if core.db.settings.game_path.as_deref().unwrap_or_default().is_empty() {
                        core.db.settings.game_path = Some(profile.root.clone());
                    }
                    core.db.settings.game_profile = Some(profile.clone());
                    core.save()?;
                    json_or(json, serde_json::json!({ "profile": profile, "proton": proton }), || {
                        println!("root:   {}", profile.root);
                        println!("prefix: {}", profile.prefix);
                        println!("runner: {}", profile.runner);
                        println!("exe:    {}", profile.exe);
                        println!("proton: {}", if proton { "yes" } else { "no (this runner cannot launch)" });
                    });
                }
                "show" => {
                    let profile = core.db.settings.game_profile.clone();
                    let proton = profile.as_ref().is_some_and(lutris::profile_proton_ready);
                    json_or(json, serde_json::json!({ "profile": profile, "proton": proton }), || match &profile {
                        Some(profile) => {
                            println!("root:   {}", profile.root);
                            println!("prefix: {}", profile.prefix);
                            println!("runner: {}", profile.runner);
                            println!("exe:    {}", profile.exe);
                            println!("proton: {}", if proton { "yes" } else { "no" });
                        }
                        None => println!("no profile imported; use `s2mm profile list` then `s2mm profile import <id>`"),
                    });
                }
                _ => bail!("unknown profile command: {sub}"),
            }
        }
        "launch" => {
            if !launch_dry_run {
                bail!("usage: s2mm launch --dry-run");
            }
            let game = core.require_game()?;
            let plan = plan::build_with_overwrite(&core.db, &core.profile, &game, &core.mods_dir(), Some(&core.paths.overwrite));
            let spec = game_launch_spec(&core, &game, &plan)?;
            println!("{}", serde_json::to_string_pretty(&spec)?);
        }
        "vfs" => {
            let game = core.require_game()?;
            let sub = args.get(1).map(String::as_str).unwrap_or("farm");
            if let Some((dry_run, argv)) = vfs_run {
                let spec = cli_vfs_run_spec(&core, &game, argv)?;
                if dry_run {
                    println!("{}", serde_json::to_string_pretty(&spec)?);
                    return Ok(());
                }
                run_vfs_command(&mut core, &game, &spec)?;
                return Ok(());
            }
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &core.profile, &game, &library, Some(&core.paths.overwrite));
            if sub == "launch" {
                let spec = game_launch_spec(&core, &game, &plan)?;
                if launch_dry_run {
                    println!("{}", serde_json::to_string_pretty(&spec)?);
                    return Ok(());
                }
                mangohud::write_config_if_enabled(&core.paths.data, &core.db.settings.mangohud)?;
                game::require_scope_manager()?;
                let staging = staging::state::Staging::new(&core.paths.data, &core.paths.overwrite);
                let operation = staging.lock_operation()?;
                staging.ensure_run_stopped()?;
                vfs::shim::ensure_shim(&core.paths.data)?;
                begin_vfs_run(&mut core, &game, &staging)?;
                let watched = std::fs::File::open(&staging.paths.lock)?;
                let mut child = spawn_staged_game(&game, &staging, &spec)?;
                drop(operation);
                let status = child.wait()?;
                wait_for_owned_shutdown(&staging);
                let _operation = staging.lock_operation()?;
                staging.finish_watched_run_locked(&game.root(), &watched)?;
                if !status.success() {
                    bail!("The Proton launch did not exit successfully");
                }
                return Ok(());
            }
            let staging = staging::state::Staging::new(&core.paths.data, &core.paths.overwrite);
            match sub {
                "farm" => {
                    let _operation = staging.lock_operation()?;
                    staging.ensure_run_stopped()?;
                    let specs = staging::farm::specs_from_plan(&plan, &core.profile);
                    let layers = staging::farm::build_layers(&specs, &staging::farm::layers_root(&core.paths.data))?;
                    let value = serde_json::json!({
                        "game": game.path,
                        "upper": core.paths.overwrite,
                        "layers": layers,
                    });
                    json_or(json, value, || {
                        print!("{}", vfs::describe(&layers, Path::new(&game.path), &core.paths.overwrite));
                    });
                    return Ok(());
                }
                "session" => {
                    match vfs::session::VfsSession::load(&core.paths.data)? {
                        Some(session) => {
                            let value = serde_json::to_value(&session)?;
                            json_or(json, value, || {
                                println!("game:    {}", session.game);
                                println!("upper:   {}", session.upper);
                                println!("work:    {}", session.work);
                                println!("layers:  {}", session.layers.len());
                                println!("origins: {}", session.origins.len());
                                println!("started: {}", session.started_at);
                            });
                        }
                        None => println!("no VFS session"),
                    }
                }
                "finish" => {
                    let _operation = staging.lock_operation()?;
                    let status = staging.status()?;
                    if status.running || status.stale_lock {
                        staging.recover_pending_locked()?;
                    }
                    vfs::session::finish(&core.paths.data, &core.paths.overwrite)?;
                    json_or(json, serde_json::json!({ "finished": true }), || {
                        println!("finished");
                    });
                }
                _ => bail!("usage: s2mm vfs farm|launch|run|session|finish"),
            }
        }
        _ => cli_usage(),
    }
    Ok(())
}

#[derive(Debug)]
enum StartupFailure {
    OperationBusy(anyhow::Error),
    Migration(anyhow::Error),
}

fn startup_game_running() -> bool {
    !cfg!(test) && crate::game::is_running()
}

fn prepare_startup_migration_with(
    staging: &staging::state::Staging,
    overwrite: &Path,
    is_game_running: impl Fn() -> bool,
) -> std::result::Result<Option<anyhow::Error>, StartupFailure> {
    let _operation = staging
        .lock_operation()
        .map_err(StartupFailure::OperationBusy)?;
    if let Err(error) = staging.recover_pending_locked_with(is_game_running) {
        // An active or unrecoverable VFS run still owns the old Overwrite
        // layout; defer migration until a later startup after recovery works.
        return Ok(Some(error));
    }
    roots::migrate_overwrite(overwrite).map_err(StartupFailure::Migration)?;
    Ok(None)
}

fn prepare_startup_migration(
    staging: &staging::state::Staging,
    overwrite: &Path,
) -> std::result::Result<Option<anyhow::Error>, StartupFailure> {
    prepare_startup_migration_with(staging, overwrite, startup_game_running)
}

fn prepare_cli_migration_with(
    staging: &staging::state::Staging,
    overwrite: &Path,
    is_game_running: impl Fn() -> bool,
) -> Result<()> {
    let _operation = staging.lock_operation()?;
    if overwrite.join(roots::OVERWRITE_LAYOUT_MARKER).exists() {
        roots::migrate_overwrite(overwrite)?;
        return Ok(());
    }
    staging.recover_pending_locked_with(is_game_running)?;
    roots::migrate_overwrite(overwrite)?;
    Ok(())
}

fn prepare_cli_migration(
    staging: &staging::state::Staging,
    overwrite: &Path,
) -> Result<()> {
    prepare_cli_migration_with(staging, overwrite, startup_game_running)
}

fn startup_failure_message(failure: &StartupFailure) -> (String, String) {
    match failure {
        StartupFailure::OperationBusy(error) => (
            tr!("S2MM is busy", "S2MM занят"),
            tr!(
                "Another S2MM operation is in progress. Close it and start S2MM again.\n\n{details}",
                "Другая операция S2MM ещё выполняется. Завершите её и снова запустите S2MM.\n\n{details}",
                details = format!("{error:#}")
            ),
        ),
        StartupFailure::Migration(error) => (
            tr!(
                "Overwrite layout migration failed",
                "Ошибка переноса раскладки Overwrite"
            ),
            tr!(
                "S2MM could not migrate the Overwrite folder and will close to protect your files.\n\n{details}",
                "S2MM не удалось перенести папку Overwrite, поэтому приложение будет закрыто для защиты файлов.\n\n{details}",
                details = format!("{error:#}")
            ),
        ),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if vfs::exec::is_exec_invocation() {
        if let Err(error) = vfs::exec::exec_from_env() {
            eprintln!("vfs exec: {error:#}");
            std::process::exit(1);
        }
        return;
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            forward_nxm(app, &argv);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = Arc::new(Paths::new(data_dir(app.handle())));
            std::fs::create_dir_all(&paths.data)?;
            let (mut db, mut recovery_warnings) = persistence::load(&paths.data, &paths.mods)?;
            db.normalize();
            if db.settings.language != "auto" {
                i18n::set(&db.settings.language);
            }
            // First-run selection stays in SetupScreen until the user confirms it.
            // A leftover VFS run or stale lock is recovered before the UI offers
            // another launch.
            let staging = staging::state::Staging::new(&paths.data, &paths.overwrite);
            match prepare_startup_migration(&staging, &paths.overwrite) {
                Ok(recovery_error) => {
                    if let Some(e) = recovery_error {
                        recovery_warnings.push(tr!(
                            "VFS recovery failed: {e:#}",
                            "Не удалось восстановить VFS: {e:#}",
                            e = e
                        ));
                    }
                }
                Err(failure) => {
                    let (title, message) = startup_failure_message(&failure);
                    eprintln!("{title}: {message}");
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(message)
                        .title(title)
                        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                        .buttons(tauri_plugin_dialog::MessageDialogButtons::Ok)
                        .show(move |_| {
                            handle.exit(1);
                        });
                    return Ok(());
                }
            }
            match nxm_startup_action(nexus::ENABLED, db.settings.nxm_handler) {
                NxmStartup::Register => {
                    // Refresh the desktop entry too: the AppImage path can change
                    // between versions or rebuilds.
                    match nexus::set_protocol_handler(true, db.settings.nxm_previous.as_deref()) {
                        Ok(Some(previous)) => db.settings.nxm_previous = Some(previous),
                        Ok(None) => {}
                        Err(e) => recovery_warnings.push(tr!(
                            "Could not register the nxm:// handler: {e:#}",
                            "Не удалось зарегистрировать обработчик nxm://: {e:#}",
                            e = e
                        )),
                    }
                }
                NxmStartup::Unregister => {
                    // A public build cannot handle nxm links. Remove the OS
                    // association, but keep the user's preference so a later
                    // Nexus build restores it.
                    let _ = nexus::set_protocol_handler(false, db.settings.nxm_previous.as_deref());
                }
                NxmStartup::Ignore => {}
            }
            let (downloads, downloads_warning) = load_downloads(&paths.data, &paths.downloads);
            if let Some(warning) = downloads_warning {
                recovery_warnings.push(warning);
            }
            let mut downloads = downloads;
            reconcile_downloads(&mut downloads, &db.mods);
            let downloads_file = paths.data.join("downloads.json");
            if !downloads.is_empty() || downloads_file.is_file() {
                if let Err(e) = write_json(&downloads_file, &downloads) {
                    recovery_warnings.push(tr!(
                        "Could not save download history: {e:#}",
                        "Не удалось сохранить историю загрузок: {e:#}",
                        e = e
                    ));
                }
            }
            let check_updates = nexus::ENABLED && db.settings.check_updates_on_start && db.settings.nexus_api_key.is_some();
            let downloads = Arc::new(Mutex::new(downloads));
            let mut core = Core {
                paths: paths.clone(),
                db,
                profile: ProfileData::default(),
                cache: PakCache::default(),
                nexus_user: None,
                recovery_warnings,
                downloads: downloads.clone(),
            };
            core.load_active_profile()?;
            let _ = app.asset_protocol_scope().allow_directory(core.mods_dir(), true);
            core.save()?;
            let app_core = AppCore {
                core: Arc::new(Mutex::new(core)),
                paths,
                downloads,
                staging_watch: Arc::new(AtomicBool::new(false)),
                staging_process: Default::default(),
            };
            app.manage(app_core.clone());

            let handle = app.handle().clone();
            let args: Vec<String> = std::env::args().collect();
            tauri::async_runtime::spawn(async move {
                forward_nxm(&handle, &args);
                if check_updates {
                    match check_updates_inner(&app_core, None).await {
                        Ok(n) if n > 0 => notice(&handle, "info", tr!("{n} mod update(s) available on Nexus", "Доступно обновлений модов на Nexus: {n}", n = n)),
                        Ok(_) => {}
                        Err(e) => notice(&handle, "error", tr!("Update check: {e:#}", "Проверка обновлений: {e:#}", e = e)),
                    }
                    let _ = handle.emit("state-changed", ());
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            detect_games,
            detect_lutris_games,
            detect_proton_runners,
            mangohud_installed,
            suggest_steam_setup,
            setup_steam_profile,
            import_launch_profile,
            save_launch_profile,
            set_game_path,
            save_settings,
            set_mod_library,
            run_game,
            run_tool,
            stop_run,
            save_tool,
            remove_tool,
            open_location,
            open_url,
            add_mods,
            reinstall_mod,
            reinstall_from_download,
            remove_mod,
            remove_mods,
            set_enabled,
            reorder_entries,
            create_separator,
            rename_separator,
            remove_separator,
            set_separator_color,
            set_collapsed,
            send_mods_to_separator,
            rescan_state,
            set_selection,
            update_mod,
            attach_generated,
            adopt_generated,
            overwrite_list,
            overwrite_import,
            overwrite_sync,
            overwrite_create_mod,
            overwrite_clear,
            set_language,
            third_party_notices,
            open_folder,
            get_conflicts,
            mod_details,
            read_mod_file,
            write_mod_file,
            import_unmanaged,
            create_profile,
            rename_profile,
            delete_profile,
            switch_profile,
            get_tweaks,
            set_tweaks,
            restore_tweaks,
            set_engine_ini_protection,
            export_engine_ini,
            import_engine_ini,
            set_tool_enabled,
            list_saves,
            read_save,
            write_save,
            restore_save,
            get_keybinds,
            rebind_key,
            nexus_login,
            nexus_logout,
            check_updates,
            nexus_update_mod,
            handle_nxm,
            get_downloads,
            install_download,
            remove_download,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(error) => {
            let text = format!("{error:?}");
            // Starting a second copy forwards its arguments over D-Bus. If the
            // running instance cannot answer, the plugin fails; that is not a
            // reason to panic in front of the user.
            if text.contains("single-instance") {
                eprintln!("S2MM is already running.");
                return;
            }
            eprintln!("failed to start S2MM: {text}");
            std::process::exit(1);
        }
    };
    app.run(|_, _| {});
}

#[cfg(test)]
mod library_tests {
    use super::*;

    fn core_with_library(data: &Path) -> Core {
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

    #[test]
    fn startup_migration_classifies_lock_contention_and_presents_localized_error() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-startup-migration-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let overwrite = data.join("overwrite");
        std::fs::create_dir_all(&overwrite).unwrap();
        let staging = staging::state::Staging::new(&data, &overwrite);

        let held = staging.lock_operation().unwrap();
        let failure = prepare_startup_migration(&staging, &overwrite).unwrap_err();
        assert!(
            matches!(failure, StartupFailure::OperationBusy(_)),
            "{failure:?}"
        );
        let (title, message) = startup_failure_message(&failure);
        assert!(title.contains("busy"), "{title}");
        assert!(
            message.contains("Another S2MM operation"),
            "{message}"
        );
        drop(held);

        for (rel, bytes) in [
            ("~mods/New.pak", b"new".as_slice()),
            (
                "Stalker2/Content/Paks/~mods/Old.pak",
                b"old".as_slice(),
            ),
        ] {
            let path = overwrite.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
        }
        let failure = prepare_startup_migration(&staging, &overwrite).unwrap_err();
        assert!(
            matches!(failure, StartupFailure::Migration(_)),
            "{failure:?}"
        );
        let (title, message) = startup_failure_message(&failure);
        assert!(
            title.contains("Overwrite layout migration failed"),
            "{title}"
        );
        assert!(
            message.contains("collision") && message.contains("Stalker2"),
            "{message}"
        );
        assert!(!overwrite.join(".s2mm-layout").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn startup_migration_defers_when_active_vfs_run_blocks_recovery() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-startup-migration-active-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let overwrite = data.join("overwrite");
        let game = root.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let legacy = overwrite.join("Stalker2/Config/engine.ini");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, b"engine").unwrap();
        let staging = staging::state::Staging::new(&data, &overwrite);
        staging.begin_vfs(&game).unwrap();

        let deferred = prepare_startup_migration_with(&staging, &overwrite, || true).unwrap();
        let error = deferred.expect("active run must defer migration");
        assert!(format!("{error:#}").contains("Stalker 2"), "{error:#}");
        assert!(legacy.is_file());
        assert!(!overwrite.join(".s2mm-layout").exists());
        assert!(!overwrite.join("GameRoot").exists());

        let recovered = prepare_startup_migration_with(&staging, &overwrite, || false).unwrap();
        assert!(recovered.is_none(), "recovery should succeed once run is gone");
        assert!(overwrite.join(".s2mm-layout").is_file());
        assert!(!legacy.exists());
        assert_eq!(
            std::fs::read(overwrite.join("GameRoot/Stalker2/Config/engine.ini")).unwrap(),
            b"engine"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cli_migration_refuses_active_vfs_run_and_migrates_after_recovery() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-cli-migration-active-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let overwrite = data.join("overwrite");
        let game = root.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let legacy = overwrite.join("Stalker2/Binaries/Win64/dwmapi.dll");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, b"dll").unwrap();
        let staging = staging::state::Staging::new(&data, &overwrite);
        staging.begin_vfs(&game).unwrap();

        let error = prepare_cli_migration_with(&staging, &overwrite, || true).unwrap_err();
        assert!(format!("{error:#}").contains("Stalker 2"), "{error:#}");
        assert!(legacy.is_file());
        assert!(!overwrite.join(".s2mm-layout").exists());
        assert!(!overwrite.join("GameRoot").exists());
        assert!(staging.paths.run.exists());
        assert!(staging.paths.lock.exists());

        prepare_cli_migration_with(&staging, &overwrite, || false).unwrap();
        assert!(overwrite.join(".s2mm-layout").is_file());
        assert!(!legacy.exists());
        assert_eq!(
            std::fs::read(overwrite.join("Win64/dwmapi.dll")).unwrap(),
            b"dll"
        );
        assert!(!overwrite.join("GameRoot").exists());
        assert!(!staging.paths.run.exists());
        assert!(!staging.paths.lock.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn overwrite_transfer_rollback_restores_files_and_cleans_staging() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-rollback-ok-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let tmp = root.join("mod.new");
        let tmp_file = tmp.join("GameRoot/file.txt");
        std::fs::create_dir_all(tmp_file.parent().unwrap()).unwrap();
        std::fs::write(&tmp_file, b"content").unwrap();
        let src = root.join("overwrite/GameRoot/Stalker2/file.txt");
        rollback_overwrite_transfer(vec![(src.clone(), tmp_file)], &tmp, &root.join("mod")).unwrap();
        assert_eq!(std::fs::read(&src).unwrap(), b"content");
        assert!(!tmp.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn overwrite_transfer_rollback_preserves_staging_when_restore_fails() {
        let root = std::env::temp_dir().join(format!(
            "s2mm-rollback-fail-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let tmp = root.join("mod.new");
        let tmp_file = tmp.join("GameRoot/file.txt");
        std::fs::create_dir_all(tmp_file.parent().unwrap()).unwrap();
        std::fs::write(&tmp_file, b"content").unwrap();
        let blocked = root.join("overwrite-blocker");
        std::fs::write(&blocked, b"not a directory").unwrap();
        let src = blocked.join("file.txt");
        let error = rollback_overwrite_transfer(
            vec![(src, tmp_file.clone())],
            &tmp,
            &root.join("mod"),
        )
        .unwrap_err();
        assert!(!error.to_string().is_empty());
        assert!(
            tmp_file.is_file(),
            "failed rollback must preserve the staging file"
        );
        assert_eq!(std::fs::read(&tmp_file).unwrap(), b"content");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unsuccessful_owned_exit_cleans_staging_and_reports_an_error_once() {
        let run = WatchTestRun::new();
        let token = run.legacy_token();
        // Keep the launcher alive during this no-op Stop. It is not a member
        // of the token session, so Stop must not suppress a subsequent failure.
        let mut child = std::process::Command::new("sh").args(["-c", "read -r action && exit 127"])
            .stdin(std::process::Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        let process = run.track(child);
        assert_eq!(game::session_pid(&token).unwrap(), None);
        run.stop();
        use std::io::Write;
        writeln!(input, "fail").unwrap();
        WatchTestRun::assert_failed_exit(&run.finish(&process, || {}));
        run.assert_cleaned();
        assert!(run.finish(&process, || {}).is_empty());
    }

    #[test]
    fn failed_launcher_before_stop_of_remaining_member_is_reported() {
        let run = WatchTestRun::new();
        let token = run.legacy_token();
        let mut member = TestChild(std::process::Command::new("sleep").arg("30")
            .env(game::RUN_TOKEN_ENV, &token).spawn().unwrap());
        let process = run.track(failing_test_launcher());
        let notices = run.finish(&process, || {
            wait_for_session_pid(&token, member.0.id());
            assert_eq!(game::session_pid(&token).unwrap(), Some(member.0.id()));
            run.stop();
            assert!(!member.0.wait().unwrap().success());
        });
        run.assert_cleaned();
        WatchTestRun::assert_failed_exit(&notices);
    }

    struct WatchTestRun {
        app_core: AppCore,
        staging: staging::state::Staging,
        game: PathBuf,
        watched: std::fs::File,
    }

    impl WatchTestRun {
        fn new() -> Self {
            let data = std::env::temp_dir().join(format!("s2mm-watch-test-{}", uuid::Uuid::new_v4()));
            let game = data.join("game");
            std::fs::create_dir_all(&game).unwrap();
            let core = core_with_library(&data);
            let staging = staging::state::Staging::new(&data, &core.paths.overwrite);
            staging.begin_vfs(&game).unwrap();
            let watched = std::fs::File::open(&staging.paths.lock).unwrap();
            let app_core = AppCore {
                paths: core.paths.clone(),
                core: Arc::new(Mutex::new(core)),
                downloads: Default::default(),
                staging_watch: Arc::new(AtomicBool::new(true)),
                staging_process: Default::default(),
            };
            Self { app_core, staging, game, watched }
        }

        fn stop(&self) {
            stop_run_impl(&mut self.app_core.lock(), &self.app_core, || panic!("watcher owns cleanup")).unwrap();
        }

        fn legacy_token(&self) -> String {
            let token = uuid::Uuid::new_v4().simple().to_string();
            let mut state: staging::state::RunState = read_json(&self.staging.paths.run).unwrap();
            state.process_token = Some(token.clone());
            write_json(&self.staging.paths.run, &state).unwrap();
            token
        }

        fn track(&self, child: Child) -> Arc<WatchedProcess> {
            WatchedProcess::register(&self.app_core, self.watched.try_clone().unwrap(), child)
        }

        fn finish(&self, process: &WatchedProcess, wait: impl FnOnce()) -> Vec<(String, String)> {
            let mut notices = Vec::new();
            finish_owned_process(
                &self.staging, &self.game, process, wait,
                |kind, message| notices.push((kind.to_owned(), message)),
            );
            notices
        }

        fn assert_cleaned(&self) {
            assert!(!self.staging.paths.run.exists());
            assert!(!self.staging.paths.lock.exists());
        }

        fn assert_failed_exit(notices: &[(String, String)]) {
            assert_eq!(notices.len(), 1);
            assert_eq!(notices[0].0, "error");
            assert!(notices[0].1.contains("127"));
        }
    }

    impl Drop for WatchTestRun {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.app_core.paths.data);
        }
    }

    struct TestChild(std::process::Child);

    impl Drop for TestChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn token_stop_preserves_failed_launcher_before_watcher_observes_exit() {
        let run = WatchTestRun::new();
        let token = run.legacy_token();
        let mut member = TestChild(std::process::Command::new("sleep").arg("30")
            .env(game::RUN_TOKEN_ENV, &token).spawn().unwrap());
        let child = failing_test_launcher();
        let pid = child.id();
        let process = run.track(child);
        wait_for_test_condition(|| !game::process_alive(pid));
        wait_for_session_pid(&token, member.0.id());
        assert_eq!(game::session_pid(&token).unwrap(), Some(member.0.id()));
        run.stop();
        assert!(!member.0.wait().unwrap().success());
        let notices = run.finish(&process, || wait_for_owned_shutdown(&run.staging));
        run.assert_cleaned();
        WatchTestRun::assert_failed_exit(&notices);
    }

    fn failing_test_launcher() -> Child {
        std::process::Command::new("sh").args(["-c", "exit 127"]).spawn().unwrap()
    }

    #[test]
    fn failed_scope_stop_after_dispatch_preserves_error_and_cleans_up() {
        use std::os::unix::fs::PermissionsExt;
        if std::env::var_os("S2MM_TEST_FAILED_STOP").is_none() {
            let dir = std::env::temp_dir().join(format!("s2mm-failed-stop-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let script = dir.join("systemctl");
            std::fs::write(&script, r#"#!/bin/sh
case "$2" in
  show)
    if [ -e "$S2MM_TEST_FAILED_STOP/stopped" ]; then
      printf 'LoadState=not-found\nActiveState=inactive\n'
    else
      printf 'LoadState=loaded\nActiveState=active\n'
    fi ;;
  stop)
    touch "$S2MM_TEST_FAILED_STOP/stopped"
    sleep 0.3
    exit 5 ;;
esac
"#).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "library_tests::failed_scope_stop_after_dispatch_preserves_error_and_cleans_up", "--nocapture"])
                .env("S2MM_TEST_FAILED_STOP", &dir).env("PATH", path).status().unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(status.success());
            return;
        }
        let run = WatchTestRun::new();
        let mut state: staging::state::RunState = read_json(&run.staging.paths.run).unwrap();
        state.process_scope = Some(format!("s2mm-run-{}.scope", uuid::Uuid::new_v4().simple()));
        write_json(&run.staging.paths.run, &state).unwrap();
        let child = std::process::Command::new("sh")
            .args(["-c", r#"while [ ! -e "$S2MM_TEST_FAILED_STOP/stopped" ]; do sleep 0.01; done; exit 127"#])
            .spawn().unwrap();
        let process = run.track(child);
        run.stop();
        let notices = run.finish(&process, || {});
        run.assert_cleaned();
        WatchTestRun::assert_failed_exit(&notices);
    }

    fn wait_for_test_condition(mut ready: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !ready() {
            assert!(std::time::Instant::now() < deadline, "test child did not reach expected state");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn wait_for_session_pid(token: &str, pid: u32) {
        // `/proc/<pid>/environ` is only populated once the freshly spawned child
        // has exec'd, so session_pid can briefly return None right after spawn.
        wait_for_test_condition(|| game::session_pid(token).unwrap() == Some(pid));
    }

    struct WatchTestScope(String);

    impl WatchTestScope {
        fn spawn(run: &WatchTestRun, payload: &str) -> (Self, Child) {
            game::require_scope_manager().unwrap();
            // The UUID is unique to this test; the production validator requires
            // the standard scope name format.
            let scope = Self(format!("s2mm-run-{}.scope", uuid::Uuid::new_v4().simple()));
            let mut state: staging::state::RunState = read_json(&run.staging.paths.run).unwrap();
            state.process_scope = Some(scope.0.clone());
            write_json(&run.staging.paths.run, &state).unwrap();
            let child = std::process::Command::new("systemd-run")
                .args(["--user", "--scope", "--quiet", "--collect", "--property=TimeoutStopSec=7s", "--unit"])
                .arg(&scope.0)
                .args(["--", "sh", "-c", payload, "s2mm-watcher-test"])
                .arg(&run.app_core.paths.data)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            (scope, child)
        }
    }

    impl Drop for WatchTestScope {
        fn drop(&mut self) {
            let _ = game::stop_scope(&self.0, || {});
        }
    }

    #[test]
    #[ignore = "requires a running systemd user manager"]
    fn scope_stop_preserves_failed_launcher_before_watcher_observes_exit() {
        let run = WatchTestRun::new();
        let (scope, mut launcher) = WatchTestScope::spawn(&run, "
            sleep 30 </dev/null &
            echo \"$!\" > \"$1/member\"
            read -r action && exit 127
        ");
        let pid = launcher.id();
        let mut input = launcher.stdin.take().unwrap();
        let process = run.track(launcher);
        let member_file = run.app_core.paths.data.join("member");
        let mut member = None;
        wait_for_test_condition(|| {
            member = std::fs::read_to_string(&member_file).ok().and_then(|pid| pid.trim().parse::<u32>().ok());
            member.is_some()
        });
        use std::io::Write;
        writeln!(input, "fail").unwrap();
        // A zombie proves exit without consuming the status the watcher needs.
        wait_for_test_condition(|| !game::process_alive(pid));
        assert!(game::process_alive(member.unwrap()));
        assert!(game::scope_running(&scope.0).unwrap());

        // Do not schedule the watcher until Stop has drained the live scope.
        run.stop();
        assert!(!game::scope_running(&scope.0).unwrap());
        assert!(!game::process_alive(member.unwrap()));
        let notices = run.finish(&process, || wait_for_owned_shutdown(&run.staging));
        run.assert_cleaned();
        WatchTestRun::assert_failed_exit(&notices);
    }

    #[test]
    #[ignore = "requires a running systemd user manager"]
    fn scope_stop_terminates_live_launcher_without_reporting_failure() {
        use std::os::unix::process::ExitStatusExt;

        let run = WatchTestRun::new();
        let (scope, launcher) = WatchTestScope::spawn(&run, "exec sleep 30");
        let executable = format!("/proc/{}/exe", launcher.id());
        let process = run.track(launcher);
        wait_for_test_condition(|| std::fs::read_link(&executable).is_ok_and(|path| path.ends_with("sleep")));
        assert!(game::scope_running(&scope.0).unwrap());

        let notices = std::thread::scope(|threads| {
            let watcher = threads.spawn(|| run.finish(&process, || wait_for_owned_shutdown(&run.staging)));
            run.stop();
            watcher.join().unwrap()
        });
        assert!(!game::scope_running(&scope.0).unwrap());
        assert_eq!(process.lock_launcher().child.try_wait().unwrap().unwrap().signal(), Some(libc::SIGTERM));
        run.assert_cleaned();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].0, "success");
    }

    #[test]
    fn intentional_stop_cleans_staging_without_reporting_process_failure() {
        let run = WatchTestRun::new();
        let token = run.legacy_token();
        let child = std::process::Command::new("sleep")
            .arg("30")
            .env(game::RUN_TOKEN_ENV, &token)
            .spawn()
            .unwrap();

        let pid = child.id();
        let process = run.track(child);
        wait_for_session_pid(&token, pid);
        assert_eq!(game::session_pid(&token).unwrap(), Some(pid));
        run.stop();
        run.stop();
        let notices = run.finish(&process, || wait_for_owned_shutdown(&run.staging));
        run.assert_cleaned();
        assert!(!process.lock_launcher().child.try_wait().unwrap().unwrap().success());
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].0, "success");
    }

    #[test]
    fn failed_launcher_and_failed_cleanup_are_reported_together() {
        let run = WatchTestRun::new();
        let process = run.track(failing_test_launcher());
        let session = vfs::session::VfsSession::path(&run.app_core.paths.data);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, b"{not json").unwrap();
        let notices = run.finish(&process, || {});
        WatchTestRun::assert_failed_exit(&notices);
        assert!(notices[0].1.contains("VFS cleanup failed"));
        assert!(run.staging.paths.run.exists());
        assert!(run.staging.paths.lock.exists());
    }

    #[test]
    fn failed_late_watcher_leaves_replacement_run_unchanged_and_silent() {
        let run = WatchTestRun::new();
        let process = run.track(failing_test_launcher());
        let notices = run.finish(&process, || {
            run.staging.finish_run(&run.game).unwrap();
            run.staging.begin_vfs(&run.game).unwrap();
        });
        assert!(notices.is_empty());
        assert!(run.staging.paths.run.exists());
        assert!(run.staging.paths.lock.exists());
    }

    #[test]
    fn moves_library_to_new_folder() {
        let data = std::env::temp_dir().join(format!("s2mm-library-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(data.join("mods/mod1")).unwrap();
        std::fs::write(data.join("mods/mod1/Mod_P.pak"), b"content").unwrap();
        let core = core_with_library(&data);
        let target = data.join("new-library");
        migrate_library(&core, &target).unwrap();
        assert_eq!(std::fs::read(target.join("mod1/Mod_P.pak")).unwrap(), b"content");
        assert!(!data.join("mods/mod1").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn rejects_non_empty_target() {
        let data = std::env::temp_dir().join(format!("s2mm-library-full-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(data.join("mods/mod1")).unwrap();
        std::fs::create_dir_all(data.join("target")).unwrap();
        std::fs::write(data.join("target/existing.txt"), b"x").unwrap();
        let core = core_with_library(&data);
        assert!(migrate_library(&core, &data.join("target")).is_err());
        assert!(data.join("mods/mod1").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    fn sample_download(path: &str, state: &str, started_at: u64) -> Download {
        Download {
            id: format!("download-{started_at}"),
            file_name: "Recovered Mod-42-1.2-1700000000.zip".into(),
            mod_id: 42,
            file_id: 7,
            mod_name: Some("Recovered Mod".into()),
            version: Some("1.2".into()),
            received: 4,
            total: Some(4),
            state: state.into(),
            error: None,
            path: path.into(),
            started_at,
            meta: Some(InstallMetaSer {
                name: Some("Recovered Mod".into()),
                version: Some("1.2".into()),
                author: Some("Author".into()),
                summary: None,
                picture_url: None,
                nexus: Some(NexusRef { game_domain: "stalker2heartofchornobyl".into(), mod_id: 42, file_id: Some(7) }),
            }),
            replace: Some("existing-mod".into()),
        }
    }

    #[test]
    fn download_roundtrip_keeps_meta_and_replace() {
        let download = sample_download("/tmp/example.zip", "done", 10);
        let json = serde_json::to_string(&download).unwrap();
        let back: Download = serde_json::from_str(&json).unwrap();
        assert_eq!(back.mod_name.as_deref(), Some("Recovered Mod"));
        assert_eq!(back.replace.as_deref(), Some("existing-mod"));
        assert!(back.meta.as_ref().and_then(|m| m.nexus.as_ref()).is_some());
    }

    #[test]
    fn normalize_downloads_marks_interrupted_and_missing() {
        let data = std::env::temp_dir().join(format!("s2mm-downloads-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&data).unwrap();
        let existing = data.join("exists.zip");
        std::fs::write(&existing, b"data").unwrap();
        let mut list = vec![
            sample_download(existing.to_str().unwrap(), "running", 1),
            sample_download("/definitely/missing-s2mm-download.zip", "done", 2),
        ];
        normalize_downloads(&mut list);
        assert_eq!(list[0].started_at, 2, "newest entry first");
        assert_eq!(list[0].state, "failed");
        assert_eq!(list[0].received, 0);
        assert_eq!(list[1].state, "failed");
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn recovers_downloads_from_folder() {
        let data = std::env::temp_dir().join(format!("s2mm-recover-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&data).unwrap();
        let archive = data.join("Recovered Mod-42-1.2-1700000000.zip");
        std::fs::write(&archive, b"data").unwrap();
        let list = recover_downloads(&data);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].state, "done");
        assert_eq!(list[0].mod_id, 42);
        assert_eq!(list[0].received, 4);
        assert!(list[0].path.ends_with("Recovered Mod-42-1.2-1700000000.zip"));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn nxm_startup_matrix() {
        assert_eq!(nxm_startup_action(true, true), NxmStartup::Register);
        assert_eq!(nxm_startup_action(true, false), NxmStartup::Ignore);
        assert_eq!(nxm_startup_action(false, true), NxmStartup::Unregister);
        assert_eq!(nxm_startup_action(false, false), NxmStartup::Ignore);
    }

    #[test]
    fn nxm_settings_roundtrip() {
        let settings = Settings { nxm_handler: true, nxm_previous: Some("vortex.desktop".into()), ..Settings::default() };
        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.nxm_handler);
        assert_eq!(back.nxm_previous.as_deref(), Some("vortex.desktop"));
    }

    fn sample_mod() -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": "mod1",
            "name": "Lootable Zone",
            "version": "2.0",
            "author": "Author",
            "summary": "Summary",
            "installedAt": 1,
            "updatedAt": 2,
            "archiveName": "Lootable Zone 2.0 1495 2.0 2026-09-02T14-18Z OxGWqGdrj.7z",
            "nexus": { "gameDomain": "stalker2heartofchornobyl", "modId": 1495, "fileId": 17552 },
            "pictureUrl": "pic",
            "notes": "",
            "selection": {},
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap()
    }

    #[test]
    fn reconcile_marks_archive_match_installed() {
        let installed = sample_mod();
        let mut download = sample_download("/tmp/recovered.7z", "done", 10);
        download.file_name = installed.archive_name.clone().unwrap();
        download.mod_id = 0;
        download.file_id = 0;
        download.mod_name = Some("recovered stem".into());
        download.version = None;
        download.meta = None;
        let mut list = vec![download];
        reconcile_downloads(&mut list, std::slice::from_ref(&installed));
        assert_eq!(list[0].state, "installed");
        assert_eq!(list[0].mod_id, 1495);
        assert_eq!(list[0].file_id, 17552);
        assert_eq!(list[0].mod_name.as_deref(), Some("Lootable Zone"));
        assert!(list[0].meta.is_some());

        reconcile_downloads(&mut list, &[installed]);
        assert_eq!(list[0].state, "installed");
    }

    #[test]
    fn reconcile_does_not_mark_other_file_installed() {
        let installed = sample_mod();
        let mut download = sample_download("/tmp/other-file.zip", "done", 10);
        download.file_name = "other-file.zip".into();
        download.mod_id = 1495;
        download.file_id = 999;
        download.meta = None;
        let mut list = vec![download];
        reconcile_downloads(&mut list, &[installed]);
        assert_eq!(list[0].state, "done");
    }

    #[test]
    fn reconcile_marks_nexus_file_match_installed() {
        let installed = sample_mod();
        let mut download = sample_download("/tmp/renamed.zip", "done", 10);
        download.file_name = "renamed.zip".into();
        download.mod_id = 1495;
        download.file_id = 17552;
        download.meta = None;
        let mut list = vec![download];
        reconcile_downloads(&mut list, &[installed]);
        assert_eq!(list[0].state, "installed");
    }

    #[test]
    fn update_available_requires_a_newer_version() {
        assert!(update_available(Some("3.0.10"), Some("3.0.9"), Some(20000), Some(19747)));
        assert!(!update_available(Some("3.0.2"), Some("3.0.9"), Some(17764), Some(19747)));
        assert!(!update_available(Some("3.0.9"), Some("3.0.9"), Some(20000), Some(19747)));
        assert!(update_available(None, None, Some(20000), Some(19747)));
        assert!(!update_available(None, None, Some(17764), Some(19747)));
    }

    #[test]
    fn normalize_clears_older_update() {
        let mut db = Db::default();
        let mut entry = sample_mod();
        entry.version = Some("3.0.9".into());
        entry.update = Some(UpdateInfo {
            available: true,
            latest_version: Some("3.0.2".into()),
            latest_file_id: Some(17764),
            checked_at: 1,
        });
        db.mods.push(entry);
        db.normalize();
        assert!(db.find_mod("mod1").unwrap().update.is_none());
    }

    #[test]
    fn normalize_keeps_newer_update() {
        let mut db = Db::default();
        let mut entry = sample_mod();
        entry.version = Some("3.0.9".into());
        entry.update = Some(UpdateInfo {
            available: true,
            latest_version: Some("3.0.10".into()),
            latest_file_id: Some(20000),
            checked_at: 1,
        });
        db.mods.push(entry);
        db.normalize();
        let update = db.find_mod("mod1").unwrap().update.as_ref().unwrap();
        assert!(update.available);
        assert_eq!(update.latest_version.as_deref(), Some("3.0.10"));
    }

    fn vfs_game_snapshot(game: &Path) -> Vec<(String, Option<Vec<u8>>)> {
        let mut entries = walkdir::WalkDir::new(game)
            .into_iter()
            .map(|entry| {
                let entry = entry.unwrap();
                let rel = entry
                    .path()
                    .strip_prefix(game)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let content = if entry.file_type().is_file() {
                    Some(std::fs::read(entry.path()).unwrap())
                } else {
                    None
                };
                (rel, content)
            })
            .collect::<Vec<_>>();
        entries.sort();
        entries
    }

    struct VfsToolFixture {
        root: PathBuf,
        core: Core,
        game: GameInfo,
        staging: staging::state::Staging,
        tool: Tool,
    }

    impl VfsToolFixture {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("s2mm-vfs-tool-{tag}-{}", uuid::Uuid::new_v4()));
            let data = root.join("data");
            let game_root = root.join("game");
            std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks/~mods")).unwrap();
            std::fs::write(game_root.join("Stalker2/Content/Paks/base.pak"), b"base").unwrap();
            std::fs::create_dir_all(&data).unwrap();
            let mut core = core_with_library(&data);
            core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
            let game = core.require_game().unwrap();
            let staging = staging::state::Staging::new(&data, &core.paths.overwrite);
            let tool = Tool {
                id: "isl".into(),
                name: "ISL Configurator".into(),
                path: game_root
                    .join("Stalker2/Improving Stashes Loot/ISL Configurator.exe")
                    .to_string_lossy()
                    .into_owned(),
                args: "--config".into(),
                work_dir: None,
            };
            Self {
                root,
                core,
                game,
                staging,
                tool,
            }
        }

        fn snapshot(&self) -> Vec<(String, Option<Vec<u8>>)> {
            vfs_game_snapshot(&self.root.join("game"))
        }

        fn assert_no_legacy_state(&self) {
            assert!(
                !self.root.join("data/deployment.json").exists(),
                "deployment.json must not be written"
            );
            assert!(!self.staging.paths.root.join("manifest.json").exists());
            assert!(!self.staging.paths.root.join("baseline.json").exists());
        }
    }

    #[test]
    fn physical_mods_files_are_reported_as_unmanaged_without_deployment_state() {
        let mut f = VfsToolFixture::new("unmanaged");
        let mods = f.root.join("game/Stalker2/Content/Paks/~mods");
        std::fs::write(mods.join("Manual_P.pak"), b"pak").unwrap();
        std::fs::create_dir_all(mods.join("Nested")).unwrap();
        std::fs::write(mods.join("Nested/Extra.utoc"), b"utoc").unwrap();
        std::fs::write(f.root.join("game/Stalker2/Content/Paks/base.pak"), b"base").unwrap();

        let state = f.core.state_view();
        assert_eq!(
            state.unmanaged,
            vec![
                "Stalker2/Content/Paks/~mods/Manual_P.pak".to_string(),
                "Stalker2/Content/Paks/~mods/Nested/Extra.utoc".to_string(),
            ]
        );
        f.assert_no_legacy_state();
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_run_records_vfs_tool_state_and_finishes_without_deployment() {
        let mut f = VfsToolFixture::new("finish");
        let before = f.snapshot();
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();

        let state = f
            .staging
            .status()
            .unwrap()
            .run
            .expect("VFS tool run must write run state");
        assert_eq!(state.kind, staging::state::RunKind::Tool);
        assert_eq!(state.tool_id.as_deref(), Some("isl"));
        assert_eq!(state.tool_name.as_deref(), Some("ISL Configurator"));
        assert!(f.core.paths.data.join("vfs/s2mm-vfs.so").is_file());
        assert!(f.core.paths.data.join("vfs/s2mm-vfs32.so").is_file());
        let session_path = vfs::session::VfsSession::path(&f.core.paths.data);
        assert!(session_path.is_file());
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);

        let watched = std::fs::File::open(&f.staging.paths.lock).unwrap();
        assert!(
            f.staging
                .finish_watched_run_locked(&f.game.root(), &watched)
                .unwrap(),
            "watched VFS tool run must finish"
        );
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_run_recovery_clears_vfs_session_and_keeps_game_unchanged() {
        let mut f = VfsToolFixture::new("recovery");
        let before = f.snapshot();
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();
        let session_path = vfs::session::VfsSession::path(&f.core.paths.data);
        assert!(session_path.is_file());

        f.staging.recover_pending_with(|| false).unwrap();
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_run_stop_uses_scope_and_finishes_without_deployment() {
        if std::env::var_os("S2MM_TEST_VFS_TOOL_STOP").is_none() {
            let dir = std::env::temp_dir()
                .join(format!("s2mm-vfs-tool-stop-{}", uuid::Uuid::new_v4()));
            let bin = dir.join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let script = bin.join("systemctl");
            std::fs::write(
                &script,
                r#"#!/bin/sh
case "$2" in
  show)
    if [ -e "$S2MM_TEST_VFS_TOOL_STOP/stopped" ]; then
      printf 'LoadState=loaded\nActiveState=inactive\n'
    else
      printf 'LoadState=loaded\nActiveState=active\n'
    fi ;;
  stop)
    touch "$S2MM_TEST_VFS_TOOL_STOP/stopped"
    exit 0 ;;
esac
"#,
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "library_tests::vfs_tool_run_stop_uses_scope_and_finishes_without_deployment",
                    "--nocapture",
                ])
                .env("S2MM_TEST_VFS_TOOL_STOP", &dir)
                .env("PATH", path)
                .status()
                .unwrap();
            let stopped = dir.join("stopped").is_file();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(status.success(), "VFS tool Stop subtest failed");
            assert!(stopped, "Stop must dispatch systemctl stop for the tool scope");
            return;
        }

        let mut f = VfsToolFixture::new("stop");
        let before = f.snapshot();
        let root = f.root.clone();
        let paths = f.core.paths.clone();
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();
        let mut state: staging::state::RunState = read_json(&f.staging.paths.run).unwrap();
        state.process_scope = Some(format!("s2mm-run-{}.scope", uuid::Uuid::new_v4().simple()));
        write_json(&f.staging.paths.run, &state).unwrap();
        let watched = std::fs::File::open(&f.staging.paths.lock).unwrap();
        let app_core = AppCore {
            paths,
            core: Arc::new(Mutex::new(f.core)),
            downloads: Default::default(),
            staging_watch: Arc::new(AtomicBool::new(true)),
            staging_process: Default::default(),
        };

        stop_run_impl(&mut app_core.lock(), &app_core, || {}).unwrap();
        let stop_marker = PathBuf::from(std::env::var_os("S2MM_TEST_VFS_TOOL_STOP").unwrap())
            .join("stopped");
        assert!(stop_marker.is_file());
        assert!(f.staging.paths.run.exists(), "watcher still owns finish");
        assert!(
            f.staging
                .finish_watched_run_locked(&f.game.root(), &watched)
                .unwrap(),
            "watched VFS tool run must finish after Stop"
        );
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!vfs::session::VfsSession::path(&app_core.paths.data).exists());
        assert!(!app_core.paths.data.join("deployment.json").exists());
        assert!(!f.staging.paths.root.join("manifest.json").exists());
        assert!(!f.staging.paths.root.join("baseline.json").exists());
        assert_eq!(vfs_game_snapshot(&root.join("game")), before);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn vfs_tool_spawn_failure_ends_run_and_keeps_game_unchanged() {
        if std::env::var_os("S2MM_TEST_VFS_TOOL_SPAWN_FAIL").is_none() {
            let dir = std::env::temp_dir()
                .join(format!("s2mm-vfs-tool-spawn-fail-{}", uuid::Uuid::new_v4()));
            let bin = dir.join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let script = bin.join("systemctl");
            std::fs::write(
                &script,
                r#"#!/bin/sh
if [ "$2" = "show" ]; then
  printf 'LoadState=not-found\nActiveState=inactive\n'
fi
exit 0
"#,
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "library_tests::vfs_tool_spawn_failure_ends_run_and_keeps_game_unchanged",
                    "--nocapture",
                ])
                .env("S2MM_TEST_VFS_TOOL_SPAWN_FAIL", "1")
                .env_remove("S2MM_TEST_BINARY")
                .env("PATH", path)
                .status()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(status.success(), "VFS tool spawn failure subtest failed");
            return;
        }

        let mut f = VfsToolFixture::new("spawn-fail");
        let before = f.snapshot();
        let error = launch_tool_run(
            &mut f.core,
            &f.game,
            &f.staging,
            &f.tool,
            std::process::Command::new("/bin/true"),
        )
        .expect_err("spawn must fail without S2MM_TEST_BINARY");
        assert!(
            format!("{error:#}").contains("Could not start the tool."),
            "spawn error: {error:#}"
        );
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!vfs::session::VfsSession::path(&f.core.paths.data).exists());
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_spawn_cleanup_failure_preserves_error() {
        let mut f = VfsToolFixture::new("spawn-cleanup-fail");
        let before = f.snapshot();
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();
        std::fs::remove_file(&f.staging.paths.run).unwrap();
        let error = spawn_tool_session(
            &f.game,
            &f.staging,
            std::process::Command::new("/bin/true"),
            &f.tool,
        )
        .expect_err("missing run state must fail spawn");
        let text = format!("{error:#}");
        assert!(
            text.contains("Could not start the tool."),
            "spawn error must be preserved: {text}"
        );
        assert!(
            text.contains("No staging run is active"),
            "original session error must be preserved: {text}"
        );
        assert!(
            text.contains("VFS cleanup also failed"),
            "cleanup error must be preserved: {text}"
        );
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_record_cleanup_failure_preserves_error() {
        let mut f = VfsToolFixture::new("record-cleanup-fail");
        let before = f.snapshot();
        vfs::shim::ensure_shim(&f.core.paths.data).unwrap();
        begin_vfs_run(&mut f.core, &f.game, &f.staging).unwrap();
        std::fs::remove_file(&f.staging.paths.run).unwrap();
        let error = record_tool_vfs_session(&f.game, &f.staging, &f.tool)
            .expect_err("missing run state must fail record");
        let text = format!("{error:#}");
        assert!(
            text.contains("No staging run is active"),
            "original session error must be preserved: {text}"
        );
        assert!(
            text.contains("VFS cleanup also failed"),
            "cleanup error must be preserved: {text}"
        );
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_lock_open_failure_finishes_vfs_run() {
        let mut f = VfsToolFixture::new("lock-open-fail");
        let before = f.snapshot();
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();
        std::fs::remove_file(&f.staging.paths.lock).unwrap();
        let error = open_tool_watched_lock(&f.game, &f.staging)
            .expect_err("missing lock file must fail");
        assert!(
            format!("{error:#}").contains("No such file or directory"),
            "original open error must be preserved: {error:#}"
        );
        assert!(!f.staging.paths.run.exists(), "run state must be cleared");
        assert!(!f.staging.paths.lock.exists(), "lock must be cleared");
        assert!(
            !vfs::session::VfsSession::path(&f.core.paths.data).exists(),
            "VFS session must be cleared"
        );
        f.assert_no_legacy_state();
        assert_eq!(f.snapshot(), before);
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_tool_lock_open_failure_preserves_cleanup_error() {
        let mut f = VfsToolFixture::new("lock-open-cleanup-fail");
        begin_tool_vfs_run(&mut f.core, &f.game, &f.staging, &f.tool).unwrap();
        std::fs::remove_file(&f.staging.paths.lock).unwrap();
        std::fs::remove_file(&f.staging.paths.run).unwrap();
        let error = open_tool_watched_lock(&f.game, &f.staging)
            .expect_err("missing lock file must fail");
        let text = format!("{error:#}");
        assert!(
            text.contains("No such file or directory"),
            "original open error must be preserved: {text}"
        );
        assert!(
            text.contains("VFS cleanup also failed"),
            "cleanup error must be preserved: {text}"
        );
        f.assert_no_legacy_state();
        std::fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn vfs_run_signal_forwarding_preserves_errno() {
        let saved_pgid = VFS_RUN_CHILD_PGID.swap(0, Ordering::SeqCst);
        let saved_signal = VFS_RUN_SIGNAL.swap(0, Ordering::SeqCst);
        VFS_RUN_CHILD_PGID.store(i32::MAX, Ordering::SeqCst);
        let preserved = unsafe {
            *libc::__errno_location() = 12345;
            forward_vfs_run_signal(libc::SIGTERM);
            *libc::__errno_location()
        };
        let recorded = VFS_RUN_SIGNAL.load(Ordering::SeqCst);
        VFS_RUN_CHILD_PGID.store(saved_pgid, Ordering::SeqCst);
        VFS_RUN_SIGNAL.store(saved_signal, Ordering::SeqCst);
        assert_eq!(
            preserved, 12345,
            "signal forwarding must restore the interrupted errno"
        );
        assert_eq!(recorded, libc::SIGTERM);
    }

    #[test]
    fn save_tool_accepts_game_relative_virtual_paths() {
        let root = std::env::temp_dir()
            .join(format!("s2mm-save-tool-virtual-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        let game_root = root.join("game");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let overlay = data.join("overwrite/GameRoot/Stalker2/Tools/Overlay Tool/overlay.exe");
        std::fs::create_dir_all(overlay.parent().unwrap()).unwrap();
        std::fs::write(&overlay, b"MZ").unwrap();
        let mut core = core_with_library(&data);
        core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
        let tool = Tool {
            id: "overlay".into(),
            name: "Overlay".into(),
            path: "Stalker2/Tools/Overlay Tool/overlay.exe".into(),
            args: String::new(),
            work_dir: Some("Stalker2/Tools/Overlay Tool".into()),
        };
        let (program, work_dir) = save_tool_paths(&core, &tool).unwrap();
        assert_eq!(program, game_root.join("Stalker2/Tools/Overlay Tool/overlay.exe"));
        assert_eq!(work_dir, Some(game_root.join("Stalker2/Tools/Overlay Tool")));

        let old_configured = Tool {
            path: game_root
                .join("STALKER2/tools/overlay tool/OVERLAY.EXE")
                .to_string_lossy()
                .into_owned(),
            work_dir: None,
            ..tool
        };
        let (program, work_dir) = save_tool_paths(&core, &old_configured).unwrap();
        assert_eq!(program, game_root.join("Stalker2/Tools/Overlay Tool/overlay.exe"));
        assert_eq!(work_dir, None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn save_tool_maps_mod_library_path_to_virtual_target() {
        let root = std::env::temp_dir()
            .join(format!("s2mm-save-tool-library-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        let game_root = root.join("game");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let library = data.join("mods");
        let source = library.join("isl/sub/tool.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let mut core = core_with_library(&data);
        core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "isl",
            "name": "isl",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [{ "src": "sub/tool.exe", "dest": "sub/tool.exe", "priority": 0 }],
                "groups": []
            },
            "forcedFiles": {
                "sub/tool.exe": "Stalker2/Content/Paks/~mods/isl/sub/tool.exe"
            }
        }))
        .unwrap();
        core.db.mods.push(entry);
        core.profile
            .entries
            .push(ProfileEntry::Mod { id: "isl".into(), enabled: true });
        let tool = Tool {
            id: "isl".into(),
            name: "ISL".into(),
            path: source.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: Some(source.parent().unwrap().to_string_lossy().into_owned()),
        };

        let (program, work_dir) = save_tool_paths(&core, &tool).unwrap();
        let virtual_program =
            game_root.join("Stalker2/Content/Paks/~mods/isl/sub/tool.exe");
        assert_eq!(program, virtual_program);
        assert_eq!(work_dir, Some(virtual_program.parent().unwrap().to_path_buf()));
        assert!(
            !program.starts_with(&library),
            "saved tool path must not be a physical library path: {}",
            program.display()
        );

        for entry in &mut core.profile.entries {
            if let ProfileEntry::Mod { id, enabled } = entry {
                if id == "isl" {
                    *enabled = false;
                }
            }
        }
        let error = save_tool_paths(&core, &tool)
            .err()
            .expect("disabled mod must not save a physical library tool path");
        let text = error.to_string();
        assert!(
            text.contains("The tool file is inside the mod library but not active in the current profile:"),
            "disabled library program error: {text:#}"
        );
        assert!(
            text.contains(&source.to_string_lossy().to_string()),
            "disabled library program error must name the physical source: {text:#}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn save_tool_maps_custom_library_path_to_virtual_target() {
        let root = std::env::temp_dir()
            .join(format!("s2mm-save-tool-custom-library-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        let game_root = root.join("game");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let custom_library = root.join("custom-library");
        let source = custom_library.join("isl/sub/tool.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let mut core = core_with_library(&data);
        core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
        core.db.settings.library_dir = Some(custom_library.to_string_lossy().into_owned());
        let entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "isl",
            "name": "isl",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [{ "src": "sub/tool.exe", "dest": "sub/tool.exe", "priority": 0 }],
                "groups": []
            },
            "forcedFiles": {
                "sub/tool.exe": "Stalker2/Content/Paks/~mods/isl/sub/tool.exe"
            }
        }))
        .unwrap();
        core.db.mods.push(entry);
        core.profile
            .entries
            .push(ProfileEntry::Mod { id: "isl".into(), enabled: true });
        let tool = Tool {
            id: "isl".into(),
            name: "ISL".into(),
            path: source.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: Some(source.parent().unwrap().to_string_lossy().into_owned()),
        };

        let (program, work_dir) = save_tool_paths(&core, &tool).unwrap();
        let virtual_program = game_root.join("Stalker2/Content/Paks/~mods/isl/sub/tool.exe");
        assert_eq!(program, virtual_program);
        assert_eq!(work_dir, Some(virtual_program.parent().unwrap().to_path_buf()));
        assert!(
            !program.starts_with(&custom_library),
            "saved tool path must not be a physical custom-library path: {}",
            program.display()
        );

        for entry in &mut core.profile.entries {
            if let ProfileEntry::Mod { id, enabled } = entry {
                if id == "isl" {
                    *enabled = false;
                }
            }
        }
        let error = save_tool_paths(&core, &tool)
            .err()
            .expect("disabled mod in a custom library must not save a physical path");
        let text = error.to_string();
        assert!(
            text.contains("The tool file is inside the mod library but not active in the current profile:"),
            "disabled custom-library program error: {text:#}"
        );
        assert!(
            text.contains(&source.to_string_lossy().to_string()),
            "disabled custom-library program error must name the physical source: {text:#}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn vfs_run_terminal_guard_leaves_background_terminal_group_unchanged() {
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(
                master >= 0,
                "posix_openpt failed: {}",
                std::io::Error::last_os_error()
            );
            assert_eq!(libc::grantpt(master), 0);
            assert_eq!(libc::unlockpt(master), 0);
            let name = libc::ptsname(master);
            assert!(!name.is_null());
            let slave = libc::open(name, libc::O_RDWR | libc::O_NOCTTY);
            assert!(
                slave >= 0,
                "open pty slave failed: {}",
                std::io::Error::last_os_error()
            );
            let session = libc::fork();
            assert!(
                session >= 0,
                "fork failed: {}",
                std::io::Error::last_os_error()
            );
            if session == 0 {
                if libc::setsid() < 0
                    || libc::ioctl(slave, libc::TIOCSCTTY, 0) < 0
                    || libc::dup2(slave, libc::STDIN_FILENO) < 0
                {
                    libc::_exit(10);
                }
                let background = libc::fork();
                if background < 0 {
                    libc::_exit(11);
                }
                if background == 0 {
                    if libc::setpgid(0, 0) < 0 {
                        libc::_exit(12);
                    }
                    let before = libc::tcgetpgrp(libc::STDIN_FILENO);
                    if before < 0 {
                        libc::_exit(13);
                    }
                    let guard = VfsRunTerminalGuard::hand_off(libc::getpid());
                    let after = libc::tcgetpgrp(libc::STDIN_FILENO);
                    let passed = matches!(&guard, Ok(None)) && after == before;
                    drop(guard);
                    libc::_exit(if passed { 0 } else { 1 });
                }
                let mut status = 0;
                if libc::waitpid(background, &mut status, 0) != background {
                    libc::_exit(14);
                }
                libc::_exit(if libc::WIFEXITED(status) {
                    libc::WEXITSTATUS(status)
                } else {
                    15
                });
            }
            libc::close(slave);
            let mut status = 0;
            assert_eq!(libc::waitpid(session, &mut status, 0), session);
            libc::close(master);
            assert!(
                libc::WIFEXITED(status),
                "terminal test child status: {status}"
            );
            assert_eq!(
                libc::WEXITSTATUS(status),
                0,
                "a background S2MM process must leave the terminal foreground group unchanged"
            );
        }
    }
}

#[cfg(test)]
mod separator_tests {
    use super::*;
    use crate::profiles::{ProfileData, ProfileEntry};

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
