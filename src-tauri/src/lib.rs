mod archive;
mod autosort;
mod deploy;
#[cfg(test)]
mod e2e_tests;
mod fomod;
mod game;
mod gvas;
mod i18n;
mod install;
mod keybinds;
mod layout;
mod lutris;
mod model;
mod nexus;
pub mod overlay;
mod pak;
mod persistence;
mod plan;
// Mode C staging: wired into apply/launch; some helpers are exercised by tests.
#[allow(dead_code)]
mod staging;
mod tools;
mod tweaks;
mod util;
mod vanilla;

use anyhow::{anyhow, bail, Context, Result};
use game::{DetectedInstall, GameInfo};
use install::InstallMeta;
use model::{Db, Deployment, LaunchMethod, ModEntry, NexusRef, Platform, Profile, ProfileMod, Settings, Tool, UpdateInfo};
use nexus::NexusUser;
use plan::{ConflictReport, ModConflicts, ModPlanInfo, PakCache};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};
use util::{now, read_json, write_json};

type Res<T> = std::result::Result<T, String>;

pub struct Paths {
    pub data: PathBuf,
    pub mods: PathBuf,
    pub downloads: PathBuf,
    pub backups: PathBuf,
    pub overwrite: PathBuf,
    pub state: PathBuf,
    pub deployment: PathBuf,
}

impl Paths {
    fn new(data: PathBuf) -> Self {
        Paths {
            mods: data.join("mods"),
            downloads: data.join("downloads"),
            backups: data.join("backups"),
            overwrite: data.join("overwrite"),
            state: data.join("state.json"),
            deployment: data.join("deployment.json"),
            data,
        }
    }
}

pub struct Core {
    paths: Arc<Paths>,
    db: Db,
    deployment: Deployment,
    cache: PakCache,
    nexus_user: Option<NexusUser>,
    recovery_warnings: Vec<String>,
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
    /// Set by Stop so a waiting game watcher can leave the poll loop even if the
    /// launcher (Steam/Lutris) never created a visible process.
    stop_requested: Arc<AtomicBool>,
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
            .map(|e| crate::util::rel_path(&root, e.path()))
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
        Some(game::inspect(Path::new(path), &self.db.settings))
    }

    fn require_game(&self) -> Result<GameInfo> {
        let g = self.game().ok_or_else(|| anyhow!(tr!("Kein Spielordner festgelegt", "No game folder set", "Папка игры не задана")))?;
        if !g.valid {
            bail!(tr!("Der Spielordner {} enthält keine Stalker-2-Installation", "The folder {} does not contain Stalker 2", "В папке {} нет Stalker 2", g.path));
        }
        Ok(g)
    }

    fn state_view(&mut self) -> StateView {
        let game = self.game();
        let library = self.mods_dir();
        let mut per_mod: BTreeMap<String, ModPlanInfo> = BTreeMap::new();
        let mut conflicts = ConflictReport::default();
        let mut pending = false;
        let mut unmanaged = Vec::new();
        let mut dll_conflicts: Vec<DllConflict> = Vec::new();
        let mut asi_loader = None;
        let mut asi_plugins = 0;
        if let Some(g) = game.as_ref().filter(|g| g.valid) {
            let plan = plan::build_with_overwrite(&self.db, g, &library, Some(&self.paths.overwrite));
            pending = plan.fingerprint != self.deployment.fingerprint
                && !(plan.files.is_empty() && self.deployment.files.is_empty());
            asi_loader = plan::find_asi_loader(g, &plan);
            asi_plugins = plan.files.iter().filter(|file| crate::util::ext_lower(&file.target) == "asi").count();
            conflicts = plan::conflicts(&plan, &mut self.cache);
            per_mod = plan.per_mod.into_iter().collect();
            unmanaged = deploy::unmanaged(g, &self.deployment);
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
        let profile = self.db.profile().clone();
        let mods = profile
            .mods
            .iter()
            .enumerate()
            .filter_map(|(i, pm)| {
                let entry = self.db.find_mod(&pm.id)?.clone();
                Some(ModView {
                    plan: per_mod.get(&pm.id).cloned().unwrap_or_default(),
                    conflicts: conflicts.per_mod.get(&pm.id).cloned().unwrap_or_default(),
                    enabled: pm.enabled,
                    priority: i + 1,
                    entry,
                })
            })
            .collect();
        let game_updated = match (&game, &self.deployment.game_build) {
            (Some(g), Some(b)) => g.build.as_ref().map(|x| x != b).unwrap_or(false) && !self.deployment.files.is_empty(),
            _ => false,
        };
        StateView {
            detected: if game.is_none() { game::detect_installs() } else { Vec::new() },
            settings: self.db.settings.clone(),
            game,
            mods,
            profiles: self.db.profiles.iter().map(|p| ProfileInfo { id: p.id.clone(), name: p.name.clone() }).collect(),
            active_profile: self.db.active_profile.clone(),
            pending,
            applied_at: self.deployment.applied_at,
            deployed_files: self.deployment.files.len(),
            unmanaged,
            overwrite: self.overwrite_files(),
            game_updated,
            nexus_user: self.nexus_user.clone(),
            nexus_enabled: nexus::ENABLED,
            data_dir: self.paths.data.to_string_lossy().into_owned(),
            library_dir: library.to_string_lossy().into_owned(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            is_linux: cfg!(target_os = "linux"),
            dll_conflicts,
            external_tools: self.db.tools.clone(),
            conflict_errors: conflicts.errors.len(),
            tools: self.tools(),
            run: self.run_view(),
            asi_loader,
            asi_plugins,
            recovery_warnings: self.recovery_warnings.clone(),
        }
    }

    fn run_view(&self) -> staging::state::RunView {
        let staging = staging::state::Staging::new(&self.paths.data, &self.paths.overwrite);
        let state = staging.status().ok().and_then(|status| status.run);
        let game_running = game::is_running();
        let tool_alive = state
            .as_ref()
            .and_then(|run| run.pid)
            .map(game::process_group_alive)
            .unwrap_or(false);
        staging::state::classify_run(state.as_ref(), game_running, tool_alive)
    }

    fn tool_mod(&self, id: Option<&String>, name_hint: &str) -> ToolMod {
        let entry = id
            .and_then(|id| self.db.find_mod(id))
            .or_else(|| self.db.mods.iter().find(|m| m.name.to_lowercase().contains(name_hint)));
        match entry {
            Some(e) => ToolMod {
                mod_id: Some(e.id.clone()),
                enabled: self.db.profile().mods.iter().any(|p| p.id == e.id && p.enabled),
                version: e.version.clone(),
            },
            None => ToolMod { mod_id: None, enabled: false, version: None },
        }
    }

    fn tools(&self) -> ToolsView {
        ToolsView { mcm: self.tool_mod(None, "mod configuration menu") }
    }

    fn insert_mod(&mut self, entry: ModEntry, enable: bool) {
        let id = entry.id.clone();
        match self.db.find_mod_mut(&id) {
            Some(existing) => *existing = entry,
            None => {
                self.db.mods.push(entry);
                if enable {
                    self.db.leave_vanilla();
                }
                let active = self.db.active_profile.clone();
                for p in &mut self.db.profiles {
                    p.mods.push(ProfileMod { id: id.clone(), enabled: enable && p.id == active });
                }
            }
        }
    }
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateView {
    settings: Settings,
    game: Option<GameInfo>,
    detected: Vec<DetectedInstall>,
    mods: Vec<ModView>,
    profiles: Vec<ProfileInfo>,
    active_profile: String,
    pending: bool,
    applied_at: u64,
    deployed_files: usize,
    unmanaged: Vec<String>,
    /// Files captured in the Overwrite layer, relative to `<data>/overwrite`.
    overwrite: Vec<String>,
    game_updated: bool,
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
                "Download durch einen Neustart unterbrochen",
                "Download interrupted by an app restart",
                "Загрузка прервана перезапуском приложения"
            ));
        }
        if matches!(d.state.as_str(), "done" | "failed") && !Path::new(&d.path).is_file() {
            d.state = "failed".into();
            d.error = Some(tr!(
                "Datei nicht mehr vorhanden",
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
                "Download-Verlauf konnte nicht gespeichert werden: {e:#}",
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
async fn set_game_path(core: State<'_, AppCore>, path: String, platform: Option<Platform>) -> Res<StateView> {
    with_core(&core, move |c| {
        let root = game::normalize_root(Path::new(&path))
            .ok_or_else(|| anyhow!(tr!("In {path} wurde kein Stalker 2 gefunden (erwartet: Ordner mit „Stalker2\\Content\\Paks“).", "No Stalker 2 found in {path} (expected a folder containing “Stalker2\\Content\\Paks”).", "В {path} не найден Stalker 2 (ожидается папка с «Stalker2\\Content\\Paks»).", path = path)))?;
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
        #[cfg(not(windows))]
        let manage_overrides_before = c.db.settings.manage_lutris_overrides;
        // The library is moved by `set_mod_library`, never by a generic settings save.
        settings.library_dir = c.db.settings.library_dir.clone();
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
        #[cfg(not(windows))]
        if manage_overrides_before && !c.db.settings.manage_lutris_overrides {
            cleanup_lutris_overrides(c);
        }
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
        let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
        staging.ensure_run_stopped()?;
        if !staging::launch::try_begin_run(&app_core.staging_watch) {
            bail!(tr!(
                "Es läuft bereits ein S2MM-Prozess. Bitte zuerst beenden.",
                "An S2MM-owned process is already running. Stop it first.",
                "Уже запущен процесс S2MM. Сначала остановите его."
            ));
        }
        app_core.stop_requested.store(false, Ordering::SeqCst);
        let overlay = overlay_ready(c, &g).unwrap_or_else(|error| {
            eprintln!("overlay: {error:#}; using deployment mode");
            None
        });
        let result = (|| -> Result<StateView> {
            let launched = match overlay {
                Some(kind) => {
                    let (session, plan) = begin_overlay_run(c, &g, &staging, kind == LaunchKind::Lutris)?;
                    match kind {
                        LaunchKind::Direct => {
                            #[cfg(target_os = "linux")]
                            {
                                let runtime = lutris::runtime_for_root(&g.root())?.ok_or_else(|| {
                                    anyhow!(tr!(
                                        "Lutris-Laufzeit nicht gefunden",
                                        "Lutris runtime not found",
                                        "Рантайм Lutris не найден"
                                    ))
                                })?;
                                let spec = direct_spec(&session, &runtime, &g, &plan)?;
                                overlay::ns::spawn(&spec)?;
                            }
                            #[cfg(not(target_os = "linux"))]
                            bail!("overlay mode is only supported on Linux");
                        }
                        LaunchKind::Lutris => game::launch(&g, &c.db.settings)?,
                    }
                    true
                }
                None => false,
            };
            if !launched {
                apply_impl(c)?;
                if let Err(error) = staging.record_session(staging::state::RunKind::Game, None, None, None) {
                    let _ = staging.finish_run(Path::new(&g.path));
                    let _ = clear_deployment(c);
                    return Err(error);
                }
                if let Err(error) = game::launch(&g, &c.db.settings) {
                    let _ = staging.finish_run(Path::new(&g.path));
                    let _ = clear_deployment(c);
                    return Err(error);
                }
            }
            let state = c.state_view();
            spawn_game_watcher(app.clone(), app_core.clone(), PathBuf::from(&g.path), staging);
            Ok(state)
        })();
        if result.is_err() {
            staging::launch::end_run(&app_core.staging_watch);
        }
        result
    })
    .await
}

/// How the overlay run exposes the mods to the game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LaunchKind {
    /// Start umu-run/Wine ourselves inside the namespace (no Lutris launch).
    Direct,
    /// Lutris launches the game through `system.prefix_command`.
    Lutris,
}

/// Overlay mode needs Linux, unprivileged user namespaces and a usable Lutris
/// runtime (direct umu/wine launch) or a free `system.prefix_command`.
#[cfg(target_os = "linux")]
fn overlay_ready(c: &mut Core, game: &GameInfo) -> Result<Option<LaunchKind>> {
    if !c.db.settings.overlay_staging || c.db.settings.launch_method != LaunchMethod::Lutris {
        return Ok(None);
    }
    if !overlay::ns::user_namespaces_available() {
        eprintln!("overlay: unprivileged user namespaces are unavailable; using deployment mode");
        return Ok(None);
    }
    let runtime = match lutris::runtime_for_root(&game.root()) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("overlay: could not read the Lutris runtime: {error:#}");
            None
        }
    };
    if let Some(runtime) = &runtime {
        if runtime.umu.is_some() && runtime.runner.is_some() {
            return Ok(Some(LaunchKind::Direct));
        }
    }
    let Some(config) = lutris::config_for_root(&game.root()) else {
        eprintln!("overlay: Lutris configuration not found; using deployment mode");
        return Ok(None);
    };
    let wrapper = overlay::launch::write_wrapper(&c.paths.data)?;
    match overlay::launch::ensure_prefix_command(&config, &wrapper)? {
        overlay::launch::PrefixStatus::Set | overlay::launch::PrefixStatus::Already => Ok(Some(LaunchKind::Lutris)),
        overlay::launch::PrefixStatus::Conflict(existing) => {
            eprintln!("overlay: Lutris prefix_command is already “{existing}”; using deployment mode");
            Ok(None)
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn overlay_ready(_c: &mut Core, _game: &GameInfo) -> Result<Option<LaunchKind>> {
    Ok(None)
}

/// Directory of the executable Lutris starts, relative to the game root.
#[cfg(target_os = "linux")]
fn overlay_exe_dir(game: &GameInfo) -> Option<String> {
    let runtime = lutris::runtime_for_root(&game.root()).ok().flatten();
    let exe = runtime
        .as_ref()
        .and_then(|runtime| runtime.exe.clone())
        .or_else(|| game.exe.as_deref().map(PathBuf::from))?;
    let dir = exe.parent()?;
    let rel = dir.strip_prefix(game.root()).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

/// Builds a session, deploys the files that cannot be overlaid and prepares
/// the work directory.
#[cfg(target_os = "linux")]
fn new_overlay_session(
    c: &Core,
    game: &GameInfo,
    plan: &plan::Plan,
    layers: &[overlay::LayerInfo],
    tag: &str,
) -> Result<overlay::session::OverlaySession> {
    let exe_dir = overlay_exe_dir(game);
    let (mounts, deploy) = overlay::plan_layout(plan, exe_dir.as_deref());
    let work = overlay::make_work(&c.paths.data, tag)?;
    let backup = c.paths.backups.join("overlay").join(uuid::Uuid::new_v4().to_string());
    let deployed = match overlay::deploy_files(Path::new(&game.path), &deploy, &backup) {
        Ok(deployed) => deployed,
        Err(error) => {
            overlay::remove_work(&work);
            return Err(error);
        }
    };
    Ok(overlay::session::OverlaySession {
        game: game.path.clone(),
        upper: c.paths.overwrite.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: layers.iter().map(|layer| layer.dir.to_string_lossy().into_owned()).collect(),
        started_at: now(),
        origins: overlay::session::origins_from_plan(plan),
        upper_before: overlay::session::upper_files(&c.paths.overwrite),
        mounts,
        deployed,
    })
}

/// Prepares the farm, session and run lock for an overlay run. The real game
/// folder is never modified; any leftover deployment from mode C is purged.
#[cfg(target_os = "linux")]
fn begin_overlay_run(
    c: &mut Core,
    game: &GameInfo,
    staging: &staging::state::Staging,
    lutris_launch: bool,
) -> Result<(overlay::session::OverlaySession, plan::Plan)> {
    let attempt = (|| -> Result<(overlay::session::OverlaySession, plan::Plan)> {
        staging.recover_pending()?;
        if !c.deployment.files.is_empty() {
            deploy::purge(game, &c.deployment)?;
            c.deployment = Deployment::default();
            write_json(&c.paths.deployment, &c.deployment)?;
        }
        let plan = plan::build_with_overwrite(&c.db, game, &c.mods_dir(), Some(&c.paths.overwrite));
        let layers = overlay::build_layers(&overlay::specs_from_plan(&plan, &c.db), &overlay::layers_root(&c.paths.data))?;
        overlay::reap_work(&c.paths.data, None);
        let session = new_overlay_session(c, game, &plan, &layers, "run")?;
        staging.begin_overlay(Path::new(&game.path))?;
        if let Err(error) = session.save(&c.paths.data) {
            overlay::restore_deployed(Path::new(&game.path), &session.deployed);
            let _ = overlay::remove_work(Path::new(&session.work));
            let _ = staging.finish_run(Path::new(&game.path));
            return Err(error);
        }
        if lutris_launch {
            let wrapper = overlay::launch::write_wrapper(&c.paths.data)?;
            if let Some(config) = lutris::config_for_root(&game.root()) {
                if let Err(error) = overlay::launch::ensure_prefix_command(&config, &wrapper) {
                    eprintln!("overlay: could not set the Lutris prefix command: {error:#}");
                }
            }
        }
        staging.record_session(staging::state::RunKind::Game, None, None, None)?;
        Ok((session, plan))
    })();
    if attempt.is_err() {
        let _ = overlay::session::OverlaySession::clear(&c.paths.data);
    }
    attempt
}

#[cfg(not(target_os = "linux"))]
fn begin_overlay_run(
    _c: &mut Core,
    _game: &GameInfo,
    _staging: &staging::state::Staging,
    _lutris_launch: bool,
) -> Result<(overlay::session::OverlaySession, plan::Plan)> {
    bail!("overlay mode is only supported on Linux");
}

/// Environment for a direct umu/Proton launch, mirroring what Lutris sets.
#[cfg(target_os = "linux")]
fn format_dll_overrides(overrides: &BTreeMap<String, String>) -> String {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, value) in overrides {
        if value.is_empty() {
            continue;
        }
        groups.entry(value.clone()).or_default().push(name.clone());
    }
    groups
        .into_iter()
        .map(|(value, names)| format!("{}={value}", names.join(",")))
        .collect::<Vec<_>>()
        .join(";")
}

/// First mount point above a path. Used for Proton's game drive: the overlay
/// mounted over the game folder would otherwise become that mount point and
/// make the game run from `S:` instead of `C:`, which breaks GOG DLC checks.
#[cfg(target_os = "linux")]
fn host_mount_point(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let mut best: Option<PathBuf> = None;
    for line in text.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields.len() < 5 {
            continue;
        }
        let mount = PathBuf::from(unescape_mountinfo(fields[4]));
        if path.starts_with(&mount) && best.as_ref().is_none_or(|current| mount.as_os_str().len() > current.as_os_str().len()) {
            best = Some(mount);
        }
    }
    best
}

/// `/proc/self/mountinfo` escapes spaces and a few other characters as octal.
#[cfg(target_os = "linux")]
fn unescape_mountinfo(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            let octal = std::str::from_utf8(&bytes[index + 1..index + 4]).ok();
            if let Some(code) = octal.and_then(|digits| u8::from_str_radix(digits, 8).ok()) {
                out.push(code);
                index += 4;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "linux")]
fn direct_spec(
    session: &overlay::session::OverlaySession,
    runtime: &lutris::Runtime,
    game: &GameInfo,
    plan: &plan::Plan,
) -> Result<overlay::ExecSpec> {
    let exe = runtime
        .exe
        .as_deref()
        .or_else(|| game.exe.as_deref().map(Path::new))
        .ok_or_else(|| anyhow!(tr!("Keine Spiel-EXE gefunden", "No game executable found", "Исполняемый файл игры не найден")))?;
    let runner = runtime
        .runner
        .as_deref()
        .ok_or_else(|| anyhow!(tr!("Lutris-Runner nicht gefunden", "Lutris runner not found", "Раннер Lutris не найден")))?;
    let umu = runtime
        .umu
        .as_deref()
        .ok_or_else(|| anyhow!(tr!("umu-run nicht gefunden", "umu-run not found", "umu-run не найден")))?;
    let cwd = Path::new(exe).parent().unwrap_or(Path::new(&session.game));

    let mut overrides = runtime.overrides.clone();
    for (name, value) in lutris_desired_overrides(game, plan) {
        overrides.insert(name, value);
    }
    let mut env: BTreeMap<String, String> = runtime.env.clone();
    env.insert("PROTONPATH".into(), runner.to_string_lossy().into_owned());
    env.insert("WINEPREFIX".into(), runtime.prefix.to_string_lossy().into_owned());
    env.insert("GAMEID".into(), "umu-default".into());
    env.insert("WINEARCH".into(), "win64".into());
    // Keep the host mount point first so Proton maps S: there and the game
    // keeps running from C:. UMU appends the overlay mount after it.
    if let Some(mount) = host_mount_point(cwd) {
        env.insert("STEAM_COMPAT_LIBRARY_PATHS".into(), mount.to_string_lossy().into_owned());
    }
    env.insert("STEAM_COMPAT_INSTALL_PATH".into(), cwd.to_string_lossy().into_owned());
    env.insert("WINEDLLOVERRIDES".into(), format_dll_overrides(&overrides));
    env.insert("DXVK_LOG_LEVEL".into(), "error".into());
    env.insert("DXVK_ENABLE_NVAPI".into(), "1".into());
    env.insert("DXVK_NVAPIHACK".into(), "0".into());
    env.insert("WINEESYNC".into(), "1".into());
    env.insert("WINEFSYNC".into(), "1".into());
    env.insert("WINEDEBUG".into(), "-all".into());

    Ok(overlay::ExecSpec {
        game: session.game.clone(),
        upper: session.upper.clone(),
        work: session.work.clone(),
        layers: session.layers.clone(),
        cwd: cwd.to_string_lossy().into_owned(),
        argv: vec![umu.to_string_lossy().into_owned(), exe.to_string_lossy().into_owned()],
        env: env.into_iter().collect(),
        mounts: session.mounts.clone(),
    })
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
            .ok_or_else(|| anyhow!(tr!("Tool nicht gefunden", "Tool not found", "Инструмент не найден")))?;
        let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
        staging.ensure_run_stopped()?;
        if !staging::launch::try_begin_run(&app_core.staging_watch) {
            bail!(tr!(
                "Es läuft bereits ein S2MM-Prozess. Bitte zuerst beenden.",
                "An S2MM-owned process is already running. Stop it first.",
                "Уже запущен процесс S2MM. Сначала остановите его."
            ));
        }
        app_core.stop_requested.store(false, Ordering::SeqCst);
        let result = (|| -> Result<StateView> {
            apply_impl(c)?;
            let mut child = match tools::launch(&tool, &game, &c.db.settings) {
                Ok(child) => child,
                Err(error) => {
                    let _ = staging.finish_run(Path::new(&game.path));
                    let _ = clear_deployment(c);
                    return Err(error);
                }
            };
            let pid = child.id();
            if let Err(error) = staging.record_session(
                staging::state::RunKind::Tool,
                Some(tool.id.clone()),
                Some(tool.name.clone()),
                Some(pid),
            ) {
                let _ = game::stop_process_tree(pid, true);
                let _ = child.wait();
                let _ = staging.finish_run(Path::new(&game.path));
                let _ = clear_deployment(c);
                return Err(error);
            }
            let state = c.state_view();
            spawn_tool_watcher(app.clone(), app_core.clone(), PathBuf::from(&game.path), staging, child);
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
        let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
        let status = staging.status()?;
        let Some(state) = status.run else {
            if game::is_running() {
                bail!(tr!(
                    "Stalker 2 wurde außerhalb von S2MM gestartet und kann hier nicht beendet werden.",
                    "Stalker 2 was started outside S2MM and cannot be stopped here.",
                    "Stalker 2 запущен вне S2MM и не может быть остановлен здесь."
                ));
            }
            return Ok(c.state_view());
        };
        match state.kind {
            staging::state::RunKind::Tool => {
                let Some(pid) = state.pid else {
                    bail!(tr!(
                        "Der Tool-Prozess ist unbekannt; der Lauf bleibt für die Wiederherstellung erhalten.",
                        "The tool process is unknown; the run is kept for recovery.",
                        "Процесс инструмента неизвестен; запуск сохранён для восстановления."
                    ));
                };
                game::stop_process_tree(pid, true)?;
            }
            staging::state::RunKind::Game => game::stop_running()?,
        }
        if app_core.staging_watch.load(Ordering::SeqCst) {
            // The watcher owns finish. The flag also wakes a Steam/Lutris launch
            // that never produced a visible game process.
            app_core.stop_requested.store(true, Ordering::SeqCst);
        } else {
            // App restart: there is no watcher to finish the run.
            staging.recover_pending()?;
            clear_deployment(c)?;
            let _ = app.emit("state-changed", ());
        }
        Ok(c.state_view())
    })
    .await
}

struct StagingWatchGuard(Arc<AtomicBool>);

impl Drop for StagingWatchGuard {
    fn drop(&mut self) {
        staging::launch::end_run(&self.0);
    }
}

fn finish_and_clear(app: &AppHandle, app_core: &AppCore, staging: &staging::state::Staging, game_path: &Path) {
    match staging.finish_run(game_path) {
        Ok(result) => {
            let cleared = {
                let mut c = app_core.lock();
                clear_deployment(&mut c)
            };
            if let Err(error) = cleared {
                eprintln!("staging: deployment clear failed: {error:#}");
                notice(
                    app,
                    "error",
                    tr!(
                        "Staging beendet, aber deployment.json konnte nicht geleert werden: {error:#}",
                        "Staging finished, but deployment.json could not be cleared: {error:#}",
                        "Staging завершён, но deployment.json не удалось очистить: {error:#}",
                        error = error
                    ),
                );
                return;
            }
            eprintln!(
                "staging: run finished; {} removed, {} restored, {} moved to Overwrite, {} configs captured, {} folders cleaned",
                result.removed, result.restored, result.moved_to_overwrite, result.captured, result.removed_dirs
            );
            notice(
                app,
                "success",
                tr!(
                    "Staging abgeschlossen: {removed} entfernt, {restored} wiederhergestellt, {moved} nach Overwrite, {captured} Konfigurationen übernommen, {dirs} Ordner aufgeräumt.",
                    "Staging finished: {removed} removed, {restored} restored, {moved} moved to Overwrite, {captured} config changes saved, {dirs} folders cleaned.",
                    "Staging завершён: удалено {removed}, восстановлено {restored}, перемещено в Overwrite {moved}, сохранено конфигураций {captured}, очищено папок {dirs}.",
                    removed = result.removed,
                    restored = result.restored,
                    moved = result.moved_to_overwrite,
                    captured = result.captured,
                    dirs = result.removed_dirs
                ),
            );
        }
        Err(error) => {
            eprintln!("staging: finish failed: {error:#}");
            notice(
                app,
                "error",
                tr!(
                    "Staging nach dem Prozessende fehlgeschlagen: {error:#}. Der Lauf bleibt für die Wiederherstellung erhalten.",
                    "Staging after process exit failed: {error:#}. The run is kept for recovery.",
                    "Staging после завершения процесса не удался: {error:#}. Запуск сохранён для восстановления.",
                    error = error
                ),
            );
        }
    }
}

/// Waits off the UI thread and finishes the staging run once the game exits.
fn spawn_game_watcher(app: AppHandle, app_core: AppCore, game_path: PathBuf, staging: staging::state::Staging) {
    std::thread::spawn(move || {
        let _guard = StagingWatchGuard(app_core.staging_watch.clone());
        let started = std::time::Instant::now();
        let outcome = staging::launch::run_until_exit_with(
            game::is_running,
            || app_core.stop_requested.load(Ordering::SeqCst),
            &staging::launch::WaitTiming::default(),
            || started.elapsed(),
            std::thread::sleep,
        );
        match outcome {
            staging::launch::WaitOutcome::Exited | staging::launch::WaitOutcome::Cancelled => {
                finish_and_clear(&app, &app_core, &staging, &game_path)
            }
            staging::launch::WaitOutcome::NeverAppeared => {
                eprintln!("staging: game did not appear within the grace period; keeping the run for recovery");
                notice(
                    &app,
                    "error",
                    tr!(
                        "Das Spiel wurde nicht gestartet. Der Staging-Lauf bleibt für die Wiederherstellung erhalten.",
                        "The game did not start. The staging run is kept for recovery.",
                        "Игра не запустилась. Staging-запуск сохранён для восстановления."
                    ),
                );
            }
            staging::launch::WaitOutcome::TimedOut => {
                eprintln!("staging: game is still running after the maximum wait; keeping the run for recovery");
                notice(
                    &app,
                    "error",
                    tr!(
                        "Das Spiel läuft noch nach der maximalen Wartezeit. Der Staging-Lauf bleibt für die Wiederherstellung erhalten.",
                        "The game is still running after the maximum wait. The staging run is kept for recovery.",
                        "Игра всё ещё работает после максимального времени ожидания. Staging-запуск сохранён для восстановления."
                    ),
                );
            }
        }
        let _ = app.emit("state-changed", ());
    });
}

fn spawn_tool_watcher(
    app: AppHandle,
    app_core: AppCore,
    game_path: PathBuf,
    staging: staging::state::Staging,
    mut child: std::process::Child,
) {
    std::thread::spawn(move || {
        let _guard = StagingWatchGuard(app_core.staging_watch.clone());
        match child.wait() {
            Ok(_) => finish_and_clear(&app, &app_core, &staging, &game_path),
            Err(error) => {
                eprintln!("staging: tool wait failed: {error:#}");
                notice(
                    &app,
                    "error",
                    tr!(
                        "Das Tool konnte nicht überwacht werden: {error:#}. Der Lauf bleibt für die Wiederherstellung erhalten.",
                        "The tool could not be watched: {error:#}. The run is kept for recovery.",
                        "Не удалось отследить инструмент: {error:#}. Запуск сохранён для восстановления.",
                        error = error
                    ),
                );
            }
        }
        let _ = app.emit("state-changed", ());
    });
}

#[tauri::command]
async fn save_tool(core: State<'_, AppCore>, tool: Tool) -> Res<StateView> {
    with_core(&core, move |c| {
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
                    "Der Arbeitsordner muss absolut sein: {}",
                    "The working directory must be absolute: {}",
                    "Рабочая папка должна быть абсолютной: {}",
                    dir.display()
                ));
            }
            if !dir.is_dir() {
                bail!(tr!(
                    "Arbeitsordner nicht gefunden: {}",
                    "Working directory not found: {}",
                    "Рабочая папка не найдена: {}",
                    dir.display()
                ));
            }
        }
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
            "Der Bibliotheksordner muss ein absoluter Pfad sein.",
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
            "Der Bibliotheksordner darf nicht in der bisherigen Bibliothek liegen.",
            "The library folder must not be inside the current library.",
            "Папка библиотеки не должна находиться внутри текущей библиотеки."
        ));
    }
    if let Some(game) = c.game().filter(|game| game.valid) {
        let game_root = normalized(&game.root());
        if target_n.starts_with(&game_root) || game_root.starts_with(&target_n) {
            bail!(tr!(
                "Der Bibliotheksordner darf nicht im Spielordner liegen.",
                "The library folder must not be inside the game folder.",
                "Папка библиотеки не должна находиться внутри папки игры."
            ));
        }
        if game::is_running() {
            bail!(tr!(
                "Bitte das Spiel schließen, bevor die Bibliothek verschoben wird.",
                "Close the game before moving the library.",
                "Закройте игру перед перемещением библиотеки."
            ));
        }
    }
    if target.exists() {
        if !target.is_dir() {
            bail!(tr!(
                "Der Zielpfad ist kein Ordner.",
                "The target path is not a folder.",
                "Целевой путь не является папкой."
            ));
        }
        if std::fs::read_dir(target)?.next().is_some() {
            bail!(tr!(
                "Der Zielordner ist nicht leer. Wähle einen leeren Ordner.",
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
                "Im Zielordner existiert bereits „{}“.",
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
                    "Bibliothek nach {} verschieben",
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

#[tauri::command]
async fn set_mod_library(app: AppHandle, core: State<'_, AppCore>, path: Option<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        let chosen = path
            .as_ref()
            .map(|path| path.trim())
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let target = chosen.clone().unwrap_or_else(|| c.paths.mods.clone());
        migrate_library(c, &target)?;
        c.db.settings.library_dir = chosen.map(|path| path.to_string_lossy().into_owned());
        c.save()?;
        let _ = app.asset_protocol_scope().allow_directory(&target, true);
        Ok(c.state_view())
    })
    .await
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
            "config" => PathBuf::from(c.game().and_then(|g| g.config_dir).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?),
            "data" => c.paths.data.clone(),
            "library" => {
                let p = c.mods_dir();
                if !p.is_dir() {
                    bail!(tr!("Bibliotheksordner nicht gefunden", "Library folder not found", "Папка библиотеки не найдена"));
                }
                p
            }
            "downloads" => c.paths.downloads.clone(),
            other => match other.strip_prefix("mod:") {
                Some(id) => {
                    let e = c.db.find_mod(id).ok_or_else(|| anyhow!(tr!("Mod nicht gefunden", "Mod not found", "Мод не найден")))?;
                    util::join_rel(&plan::mod_files_dir(&c.mods_dir(), id), &e.layout.root)
                }
                None => bail!(tr!("Unbekannter Ort", "Unknown location", "Неизвестное расположение")),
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
        return Err(tr!("Ungültige URL", "Invalid URL", "Недопустимый URL"));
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

fn install_one(core: &AppCore, src: &Path, meta: InstallMeta, replace: Option<String>, enable: bool) -> Result<ModEntry> {
    let existing = replace.and_then(|id| core.lock().db.find_mod(&id).cloned());
    let library = core.lock().mods_dir();
    std::fs::create_dir_all(&library)?;
    let entry = install::stage(&library, src, meta, existing.as_ref())?;
    let mut c = core.lock();
    c.insert_mod(entry.clone(), enable);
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
            .ok_or_else(|| anyhow!(tr!("Mod nicht gefunden", "Mod not found", "Мод не найден")))?;
        let archive_name = entry
            .archive_name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| anyhow!(tr!("Für diesen Mod ist kein Download-Archiv vorhanden.", "No download archive is available for this mod.", "Для этого мода нет архива в загрузках.")))?;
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
                "Archiv „{name}“ wurde in den Downloads nicht gefunden.",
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
    let mut removed: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        if let Some(entry) = c.db.mods.iter().find(|entry| &entry.id == id) {
            removed.push((entry.id.clone(), entry.name.clone()));
        }
    }
    if removed.is_empty() {
        return Ok(());
    }
    for (id, _) in &removed {
        c.db.mods.retain(|entry| &entry.id != id);
    }
    c.db.normalize();
    c.save()?;
    for (id, name) in removed {
        let dir = library.join(&id);
        if dir.exists() {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                c.recovery_warnings.push(tr!(
                    "Dateien von „{name}“ konnten nicht gelöscht werden: {e}",
                    "Files for “{name}” could not be deleted: {e}",
                    "Не удалось удалить файлы мода «{name}»: {e}",
                    name = name,
                    e = e
                ));
            }
        }
    }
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

#[tauri::command]
async fn set_enabled(core: State<'_, AppCore>, ids: Vec<String>, enabled: bool) -> Res<StateView> {
    with_core(&core, move |c| {
        if enabled {
            c.db.leave_vanilla();
        }
        for pm in c.db.profile_mut().mods.iter_mut().filter(|pm| ids.contains(&pm.id)) {
            pm.enabled = enabled;
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn reorder_mods(core: State<'_, AppCore>, ids: Vec<String>) -> Res<StateView> {
    with_core(&core, move |c| {
        let profile = c.db.profile_mut();
        let mut next: Vec<ProfileMod> = ids
            .iter()
            .filter_map(|id| profile.mods.iter().find(|m| &m.id == id).cloned())
            .collect();
        for m in &profile.mods {
            if !next.iter().any(|n| n.id == m.id) {
                next.push(m.clone());
            }
        }
        profile.mods = next;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn set_selection(core: State<'_, AppCore>, id: String, selection: BTreeMap<String, Vec<String>>) -> Res<StateView> {
    with_core(&core, move |c| {
        let m = c.db.find_mod_mut(&id).ok_or_else(|| anyhow!(tr!("Mod nicht gefunden", "Mod not found", "Мод не найден")))?;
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

#[tauri::command]
async fn update_mod(core: State<'_, AppCore>, id: String, patch: ModPatch) -> Res<StateView> {
    with_core(&core, move |c| {
        let forced_clean: Option<BTreeMap<String, String>> = patch
            .forced_files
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
                            "Ungültiger Zielpfad: {target}",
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
        let forced_dirs_clean: Option<BTreeMap<String, String>> = patch
            .forced_dirs
            .map(|dirs| {
                let mut clean = BTreeMap::new();
                for (logical, target) in dirs {
                    let logical = logical.trim().to_string();
                    if logical.is_empty() {
                        continue;
                    }
                    let Some(target) = plan::normalize_forced_target(&target) else {
                        bail!(tr!(
                            "Ungültiger Zielordner: {target}",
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
        let m = c.db.find_mod_mut(&id).ok_or_else(|| anyhow!(tr!("Mod nicht gefunden", "Mod not found", "Мод не найден")))?;
        if let Some(n) = patch.name.filter(|n| !n.trim().is_empty()) {
            m.name = n.trim().to_string();
        }
        if let Some(v) = patch.version {
            m.version = Some(v).filter(|v| !v.trim().is_empty());
        }
        if let Some(n) = patch.notes {
            m.notes = n;
        }
        if let Some(cat) = patch.category {
            m.category = Some(cat).filter(|c| !c.trim().is_empty());
        }
        if let Some(nid) = patch.nexus_mod_id {
            m.nexus = (nid > 0).then(|| NexusRef { game_domain: game::NEXUS_DOMAIN.into(), mod_id: nid, file_id: None });
            m.update = None;
        }
        if let Some(files) = patch.excluded_files {
            m.excluded_files = files.into_iter().filter(|path| !path.trim().is_empty()).collect();
        }
        if let Some(clean) = forced_clean {
            m.forced_files = clean;
        }
        if let Some(clean) = forced_dirs_clean {
            m.forced_dirs = clean;
        }
        if let Some(targets) = patch.dll_targets {
            let mut clean = BTreeMap::new();
            for (logical, name) in targets {
                let logical = logical.trim().to_string();
                let lower = logical.to_lowercase();
                if logical.is_empty() || !lower.ends_with(".dll") {
                    bail!(tr!(
                        "Nur DLL-Dateien können einem Injektionsnamen zugeordnet werden.",
                        "Only DLL files can be assigned an injection name.",
                        "Имя инъекции можно задать только для DLL-файлов."
                    ));
                }
                let Some(name) = plan::injection_name(&name) else {
                    bail!(tr!(
                        "Unbekannter DLL-Injektionsname: {name}",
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
                        "Der Injektionsname {name} ist innerhalb dieses Mods doppelt vergeben.",
                        "The injection name {name} is assigned twice within this mod.",
                        "Имя инъекции {name} назначено в этом моде дважды.",
                        name = name
                    ));
                }
            }
            m.dll_targets = clean;
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn autosort_preview(core: State<'_, AppCore>) -> Res<Vec<autosort::SortEntry>> {
    with_core(&core, |c| {
        let g = c.require_game()?;
        let profile = c.db.profile().clone();
        let library = c.mods_dir();
        let mut inputs = Vec::new();
        for (i, pm) in profile.mods.iter().enumerate() {
            let Some(entry) = c.db.find_mod(&pm.id) else { continue };
            let (files, info) = plan::plan_mod(&c.db, &g, &library, &pm.id, i + 1);
            let assets = files
                .iter()
                .filter(|f| matches!(util::ext_lower(&f.logical).as_str(), "pak" | "utoc"))
                .map(|f| c.cache.assets(&f.src).map(|a| a.len()).unwrap_or(0))
                .sum();
            inputs.push(autosort::SortInput { id: pm.id.clone(), name: entry.name.clone(), kinds: info.kinds.into_iter().collect(), assets });
        }
        Ok(autosort::sort(&inputs))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplyOutcome {
    state: StateView,
    placed: usize,
    removed: usize,
    kept: usize,
    /// Names of generated patches whose file was changed outside the manager
    /// (for example by a tool) and adopted back into the library.
    generated: Vec<String>,
}

fn target_basename(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_lowercase()
}

fn looks_generated_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with("_p") || lower.ends_with(" p") || lower.ends_with("-p")
}

/// Targets of a mod keyed by file name. Used to give a generated patch the same
/// game path as the mod it patches.
fn targets_by_name(db: &Db, g: &GameInfo, library: &Path, id: &str) -> BTreeMap<String, String> {
    let prio = db.profile().mods.iter().position(|m| m.id == id).map(|i| i + 1).unwrap_or(1);
    let (files, _) = plan::plan_mod(db, g, library, id, prio);
    let mut map = BTreeMap::new();
    for f in files {
        map.entry(target_basename(&f.target)).or_insert(f.target);
    }
    map
}

fn fixed_targets_for_generated(db: &Db, g: &GameInfo, library: &Path, generated_id: &str, base_id: &str) -> Result<BTreeMap<String, String>> {
    let base = targets_by_name(db, g, library, base_id);
    let (files, _) = plan::plan_mod(db, g, library, generated_id, 1);
    let mut fixed = BTreeMap::new();
    for f in files {
        if let Some(target) = base.get(&target_basename(&f.target)) {
            fixed.insert(f.logical, target.clone());
        }
    }
    if fixed.is_empty() {
        bail!(tr!(
            "Keine Datei des generierten Mods passt zu „{}“.",
            "No file of the generated mod matches “{}”.",
            "Ни один файл сгенерированного мода не совпадает с «{}».",
            db.find_mod(base_id).map(|m| m.name.clone()).unwrap_or_default()
        ));
    }
    Ok(fixed)
}

fn move_after_base(db: &mut Db, generated_id: &str, base_id: &str) {
    for profile in &mut db.profiles {
        let Some(pos) = profile.mods.iter().position(|m| m.id == generated_id) else { continue };
        let enabled = profile.mods[pos].enabled;
        profile.mods.remove(pos);
        let item = ProfileMod { id: generated_id.to_string(), enabled };
        if let Some(base) = profile.mods.iter().position(|m| m.id == base_id) {
            profile.mods.insert(base + 1, item);
        } else {
            profile.mods.push(item);
        }
    }
}

fn attach_generated_impl(c: &mut Core, generated_id: &str, base_id: &str) -> Result<()> {
    if generated_id == base_id {
        bail!(tr!("Ein Mod kann nicht sein eigener Patch sein.", "A mod cannot be its own patch.", "Мод не может быть патчем самого себя."));
    }
    let g = c.require_game()?;
    let library = c.mods_dir();
    if c.db.find_mod(base_id).is_none() || c.db.find_mod(generated_id).is_none() {
        bail!(tr!("Mod nicht gefunden", "Mod not found", "Мод не найден"));
    }
    let fixed = fixed_targets_for_generated(&c.db, &g, &library, generated_id, base_id)?;
    let base_name = c.db.find_mod(base_id).map(|m| m.name.clone()).unwrap_or_default();
    if let Some(entry) = c.db.find_mod_mut(generated_id) {
        entry.generated_from = Some(base_id.to_string());
        entry.fixed_targets = fixed;
        entry.updated_at = now();
        if !entry.name.to_lowercase().contains("patch") {
            entry.name = format!("{base_name} — patch");
        }
    }
    move_after_base(&mut c.db, generated_id, base_id);
    c.save()
}

fn adopt_generated_impl(c: &mut Core, path: &str, base_id: &str) -> Result<String> {
    let g = c.require_game()?;
    let library = c.mods_dir();
    let rel = path.replace('\\', "/");
    if !rel.starts_with(&format!("{}/", g.mods_dir)) {
        bail!(tr!("Die Datei liegt nicht in ~mods.", "The file is not inside ~mods.", "Файл находится не в ~mods."));
    }
    let abs = g.abs(&rel);
    if !abs.is_file() {
        bail!(tr!("Datei nicht gefunden: {}", "File not found: {}", "Файл не найден: {}", rel));
    }
    let base_name = c
        .db
        .find_mod(base_id)
        .map(|m| m.name.clone())
        .ok_or_else(|| anyhow!(tr!("Basis-Mod nicht gefunden", "Base mod not found", "Базовый мод не найден")))?;
    let entry = install::stage(
        &library,
        &abs,
        InstallMeta { name: Some(format!("{base_name} — patch")), ..Default::default() },
        None,
    )?;
    let fixed = match fixed_targets_for_generated(&c.db, &g, &library, &entry.id, base_id) {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(library.join(&entry.id));
            return Err(e);
        }
    };
    let id = entry.id.clone();
    let mut entry = entry;
    entry.generated_from = Some(base_id.to_string());
    entry.fixed_targets = fixed;
    entry.updated_at = now();
    c.insert_mod(entry, true);
    move_after_base(&mut c.db, &id, base_id);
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
        let src = g.abs(&rel);
        if !src.is_file() {
            continue;
        }
        let dst = root.join(&rel);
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
    let prio = c.db.profile().mods.iter().position(|m| m.id == mod_id).map(|i| i + 1).unwrap_or(1);
    let (planned, _) = plan::plan_mod(&c.db, &g, &library, mod_id, prio);
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    for f in planned {
        by_name.entry(target_basename(&f.target)).or_insert(f.logical);
    }
    let files = c.overwrite_files();
    let mut n = 0;
    for rel in files {
        if let Some(only) = only {
            if !rel.eq_ignore_ascii_case(only) {
                continue;
            }
        }
        let src = c.overwrite_dir().join(&rel);
        if !src.is_file() {
            continue;
        }
        let logical = by_name.get(&target_basename(&rel)).cloned().unwrap_or_else(|| overwrite_mod_logical(&rel));
        let dst = plan::mod_files_dir(&library, mod_id).join(&logical);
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

fn overwrite_create_mod_impl(c: &mut Core, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!(tr!("Name darf nicht leer sein", "Name must not be empty", "Имя не может быть пустым"));
    }
    let files = c.overwrite_files();
    if files.is_empty() {
        bail!(tr!("Overwrite ist leer", "Overwrite is empty", "Overwrite пуст"));
    }
    let library = c.mods_dir();
    let entry = install::stage(
        &library,
        &c.overwrite_dir(),
        InstallMeta { name: Some(name.to_string()), ..Default::default() },
        None,
    )?;
    let id = entry.id.clone();
    c.clear_overwrite()?;
    c.insert_mod(entry, true);
    c.save()?;
    Ok(id)
}

/// A tool can drop a new pak into ~mods. Match it against the enabled mods:
/// - if a generated/duplicate entry with that pak name already exists, update its
///   library file and attach it to the base mod;
/// - otherwise, if exactly one base mod owns that name, create a generated patch.
fn adopt_unmanaged_generated(c: &mut Core, g: &GameInfo, library: &Path) -> Result<Vec<String>> {
    let unmanaged = deploy::unmanaged(g, &c.deployment);
    if unmanaged.is_empty() {
        return Ok(Vec::new());
    }
    #[derive(Clone)]
    struct Candidate {
        id: String,
        name: String,
        generated: bool,
        generated_from: Option<String>,
        logical: String,
    }
    let mut owners: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
    for pm in c.db.profile().mods.iter().filter(|m| m.enabled) {
        let Some(entry) = c.db.find_mod(&pm.id) else { continue };
        let (files, _) = plan::plan_mod(&c.db, g, library, &pm.id, 1);
        for f in files {
            owners.entry(target_basename(&f.target)).or_default().push(Candidate {
                id: pm.id.clone(),
                name: entry.name.clone(),
                generated: entry.generated_from.is_some(),
                generated_from: entry.generated_from.clone(),
                logical: f.logical,
            });
        }
    }
    let mut adopted = Vec::new();
    for path in unmanaged {
        let ext = std::path::Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "pak" {
            continue;
        }
        let name = target_basename(&path);
        let Some(candidates) = owners.get(&name) else { continue };
        let patch = candidates
            .iter()
            .find(|c| c.generated)
            .or_else(|| candidates.iter().find(|c| looks_generated_name(&c.name)));
        let base = candidates
            .iter()
            .filter(|c| Some(&c.id) != patch.map(|p| &p.id) && !c.generated)
            .find(|c| !looks_generated_name(&c.name))
            .or_else(|| candidates.iter().find(|c| Some(&c.id) != patch.map(|p| &p.id) && !c.generated));
        if let Some(patch) = patch {
            let abs = g.abs(&path);
            let src = plan::mod_files_dir(library, &patch.id).join(&patch.logical);
            if let Some(parent) = src.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = src.with_extension("generated.tmp");
            std::fs::copy(&abs, &tmp)?;
            std::fs::rename(&tmp, &src)?;
            if let Some(entry) = c.db.find_mod_mut(&patch.id) {
                entry.updated_at = now();
            }
            let attached = patch.generated_from.is_some()
                || base.map(|b| attach_generated_impl(c, &patch.id, &b.id).is_ok()).unwrap_or(false);
            if attached {
                let _ = std::fs::remove_file(&abs);
                adopted.push(name);
            }
            continue;
        }
        if candidates.len() == 1 {
            let base_id = candidates[0].id.clone();
            if adopt_generated_impl(c, &path, &base_id).is_ok() {
                adopted.push(name);
            }
        }
    }
    Ok(adopted)
}

/// A tool that writes into the game folder can change a generated patch in place.
/// Copy that file back into the library before the next plan overwrites it.
fn capture_changed_generated(c: &mut Core, g: &GameInfo, library: &Path) -> Result<Vec<String>> {
    let mut adopted = Vec::new();
    for f in c.deployment.files.clone() {
        let ext = std::path::Path::new(&f.target)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "pak" | "utoc" | "ucas") {
            continue;
        }
        let abs = g.abs(&f.target);
        let Ok(meta) = std::fs::metadata(&abs) else { continue };
        if meta.len() == f.size {
            continue;
        }
        let Some(entry) = c.db.find_mod(&f.mod_id) else { continue };
        // The deployed file may belong to the generated patch itself, or to the base
        // mod when the patch has not been applied yet. In both cases the tool's new
        // content belongs to the generated patch entry.
        let target_entry = if entry.generated_from.is_some() {
            Some(entry)
        } else {
            c.db.mods.iter().find(|m| {
                m.generated_from.as_deref() == Some(entry.id.as_str())
                    && m.fixed_targets.values().any(|target| target.eq_ignore_ascii_case(&f.target))
            })
        };
        let Some(target_entry) = target_entry else { continue };
        let Some(logical) = target_entry
            .fixed_targets
            .iter()
            .find(|(_, target)| target.eq_ignore_ascii_case(&f.target))
            .map(|(logical, _)| logical.clone())
        else {
            continue;
        };
        let entry_id = target_entry.id.clone();
        let entry_name = target_entry.name.clone();
        let src = plan::mod_files_dir(library, &entry_id).join(&logical);
        if let Some(parent) = src.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = src.with_extension("generated.tmp");
        std::fs::copy(&abs, &tmp).with_context(|| tr!("Generierten Patch übernehmen", "Adopting generated patch", "Принятие сгенерированного патча"))?;
        std::fs::rename(&tmp, &src).with_context(|| tr!("Generierten Patch ersetzen", "Replacing generated patch", "Замена сгенерированного патча"))?;
        if let Some(entry) = c.db.find_mod_mut(&entry_id) {
            entry.updated_at = now();
        }
        adopted.push(entry_name);
    }
    if !adopted.is_empty() {
        c.save()?;
    }
    Ok(adopted)
}

#[cfg(not(windows))]
fn lutris_desired_overrides(game: &GameInfo, plan: &plan::Plan) -> BTreeMap<String, String> {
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

#[cfg(not(windows))]
fn sync_lutris_overrides(c: &mut Core, game: &GameInfo, plan: &plan::Plan) {
    if !c.db.settings.manage_lutris_overrides || c.db.settings.launch_method != LaunchMethod::Lutris {
        return;
    }
    let Some(config) = crate::lutris::config_for_root(&game.root()) else {
        c.recovery_warnings.push(tr!(
            "Lutris-Konfiguration für dieses Spiel wurde nicht gefunden; DLL-Overrides wurden nicht gesetzt.",
            "The Lutris configuration for this game was not found; DLL overrides were not set.",
            "Конфигурация Lutris для этой игры не найдена; DLL-overrides не были заданы."
        ));
        return;
    };
    let desired = lutris_desired_overrides(game, plan);
    let state = c.paths.data.join("lutris-overrides.json");
    match crate::lutris::sync_overrides(&config, &desired, &state) {
        Ok(report) => {
            for key in report.conflicts {
                c.recovery_warnings.push(tr!(
                    "Lutris-DLL-Override „{key}“ wurde nicht geändert, weil bereits ein anderer Wert gesetzt ist.",
                    "Lutris DLL override “{key}” was left unchanged because a different value is already set.",
                    "DLL-override Lutris «{key}» не изменён, так как уже задано другое значение.",
                    key = key
                ));
            }
        }
        Err(e) => c.recovery_warnings.push(tr!(
            "Lutris-DLL-Overrides konnten nicht aktualisiert werden: {e:#}",
            "Could not update Lutris DLL overrides: {e:#}",
            "Не удалось обновить DLL-overrides Lutris: {e:#}",
            e = e
        )),
    }
}

#[cfg(not(windows))]
fn cleanup_lutris_overrides(c: &mut Core) {
    let state = c.paths.data.join("lutris-overrides.json");
    if let Err(e) = crate::lutris::cleanup_overrides(&state) {
        c.recovery_warnings.push(tr!(
            "Lutris-DLL-Overrides konnten nicht entfernt werden: {e:#}",
            "Could not remove Lutris DLL overrides: {e:#}",
            "Не удалось удалить DLL-overrides Lutris: {e:#}",
            e = e
        ));
    }
}

/// Recovers a leftover staging run before a flow that rewrites the deployment.
/// The recovery check refuses while the game is running and changes nothing then.
fn recover_active_staging_run(c: &Core) -> Result<()> {
    let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
    let status = staging.status()?;
    if !status.running && !status.stale_lock {
        return Ok(());
    }
    staging.recover_pending().with_context(|| {
        tr!(
            "Der vorherige Staging-Lauf konnte nicht wiederhergestellt werden; der Vorgang wurde abgebrochen.",
            "The previous staging run could not be recovered; the operation was aborted.",
            "Предыдущий staging-запуск не удалось восстановить; операция прервана."
        )
    })?;
    Ok(())
}

fn clear_deployment(c: &mut Core) -> Result<()> {
    c.deployment = Deployment::default();
    write_json(&c.paths.deployment, &c.deployment)
}

fn apply_impl(c: &mut Core) -> Result<ApplyOutcome> {
    let g = c.require_game()?;
    let library = c.mods_dir();
    let mut generated = capture_changed_generated(c, &g, &library)?;
    generated.extend(adopt_unmanaged_generated(c, &g, &library)?);
    let plan = plan::build_with_overwrite(&c.db, &g, &library, Some(&c.paths.overwrite));
    // Mode C: snapshot before touching the game. A run left over from an
    // earlier apply/launch is recovered first; recovery refuses while the
    // game/tool is running and never deploys on top of stale state.
    let staging = staging::state::Staging::new(&c.paths.data, &c.paths.overwrite);
    if let Err(error) = staging.begin_apply_run(Path::new(&g.path), &plan, &c.deployment) {
        match error {
            staging::state::BeginRunError::Recovery(error) => bail!(tr!(
                "Der vorherige Staging-Lauf konnte nicht wiederhergestellt werden: {error:#}. Bitte zuerst „staging recover“ ausführen.",
                "The previous staging run could not be recovered: {error:#}. Run `staging recover` first.",
                "Предыдущий staging-запуск не удалось восстановить: {error:#}. Сначала выполните «staging recover».",
                error = error
            )),
            staging::state::BeginRunError::AlreadyRunning { .. } => bail!(tr!(
                "Ein Staging-Lauf ist bereits aktiv. Bitte zuerst „staging recover“ ausführen.",
                "A staging run is already active. Run `staging recover` first.",
                "Staging-запуск уже активен. Сначала выполните «staging recover»."
            )),
            other => return Err(anyhow::Error::new(other)),
        }
    }
    let r = deploy::apply(&g, &plan, &c.deployment, &c.paths.backups, c.db.settings.use_hardlinks)?;
    // deploy::apply may create new backups for replaced game files. Record
    // them before the deployment is persisted so recovery can restore them.
    staging.record_deployment(Path::new(&g.path), &plan, &r.deployment)?;
    c.deployment = r.deployment;
    write_json(&c.paths.deployment, &c.deployment)?;
    #[cfg(not(windows))]
    sync_lutris_overrides(c, &g, &plan);
    Ok(ApplyOutcome { state: c.state_view(), placed: r.placed, removed: r.removed, kept: r.kept, generated })
}

#[tauri::command]
async fn apply(core: State<'_, AppCore>) -> Res<ApplyOutcome> {
    with_core(&core, apply_impl).await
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

#[tauri::command]
async fn purge(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, |c| {
        let g = c.require_game()?;
        recover_active_staging_run(c)?;
        deploy::purge(&g, &c.deployment)?;
        c.deployment = Deployment::default();
        write_json(&c.paths.deployment, &c.deployment)?;
        #[cfg(not(windows))]
        cleanup_lutris_overrides(c);
        Ok(c.state_view())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VanillaOutcome {
    state: StateView,
    report: vanilla::VanillaReport,
}

#[tauri::command]
async fn restore_vanilla(core: State<'_, AppCore>, options: vanilla::VanillaOptions) -> Res<VanillaOutcome> {
    with_core(&core, move |c| {
        let g = c.require_game()?;
        recover_active_staging_run(c)?;
        let config = vanilla::config_dirs(config_dir(c).as_deref());
        let report = vanilla::restore(&g, &c.deployment, options, &c.paths.data.join("vanilla-sicherung"), &config)?;
        c.deployment = Deployment::default();
        write_json(&c.paths.deployment, &c.deployment)?;
        c.db.active_profile = model::VANILLA_ID.into();
        c.db.settings.first_run_done = true;
        #[cfg(not(windows))]
        cleanup_lutris_overrides(c);
        c.save()?;
        Ok(VanillaOutcome { state: c.state_view(), report })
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
async fn finish_first_run(core: State<'_, AppCore>) -> Res<StateView> {
    with_core(&core, |c| {
        c.db.settings.first_run_done = true;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn open_folder(_app: AppHandle, core: State<'_, AppCore>, path: String) -> Res<()> {
    // Only folders inside S2MM's data directory.
    let p = PathBuf::from(&path);
    if !p.starts_with(&core.paths.data) || !p.is_dir() {
        return Err(tr!("Ordner nicht erlaubt", "Folder not allowed", "Папка не разрешена"));
    }
    util::open_external(&path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_conflicts(core: State<'_, AppCore>) -> Res<ConflictReport> {
    with_core(&core, |c| {
        let g = c.require_game()?;
        let library = c.mods_dir();
        let plan = plan::build_with_overwrite(&c.db, &g, &library, Some(&c.paths.overwrite));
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
        let prio = c.db.profile().mods.iter().position(|m| m.id == id).map(|i| i + 1).unwrap_or(1);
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
        for f in plan::build_with_overwrite(&c.db, &g, &library, Some(&c.paths.overwrite)).files {
            if let Some(rest) = f.target.strip_prefix(&prefix) {
                if !rest.contains('/') && rest.to_lowercase().ends_with(".dll") {
                    occupied.insert(rest.to_lowercase());
                }
            }
        }
        let files_dir = plan::mod_files_dir(&library, &id);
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
    let base = plan::mod_files_dir(&library, id).canonicalize()?;
    let p = util::join_rel(&base, rel).canonicalize().context(tr!("Datei nicht gefunden", "File not found", "Файл не найден"))?;
    if !p.starts_with(&base) {
        bail!(tr!("Ungültiger Pfad", "Invalid path", "Недопустимый путь"));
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
        let mods = if copy_current {
            c.db.profile().mods.clone()
        } else {
            c.db.profile().mods.iter().map(|m| ProfileMod { id: m.id.clone(), enabled: false }).collect()
        };
        let id = uuid::Uuid::new_v4().simple().to_string();
        c.db.profiles.push(Profile { id: id.clone(), name: name.trim().to_string(), mods });
        c.db.active_profile = id;
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn rename_profile(core: State<'_, AppCore>, id: String, name: String) -> Res<StateView> {
    with_core(&core, move |c| {
        if id == model::VANILLA_ID {
            bail!(tr!("Das Vanilla-Profil kann nicht umbenannt werden", "The Vanilla profile cannot be renamed", "Профиль Vanilla нельзя переименовать"));
        }
        if let Some(p) = c.db.profiles.iter_mut().find(|p| p.id == id) {
            p.name = name.trim().to_string();
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn delete_profile(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        if id == model::VANILLA_ID {
            bail!(tr!("Das Vanilla-Profil kann nicht gelöscht werden", "The Vanilla profile cannot be deleted", "Профиль Vanilla нельзя удалить"));
        }
        if c.db.profiles.len() <= 2 {
            bail!(tr!("Das letzte eigene Profil kann nicht gelöscht werden", "Your last own profile cannot be deleted", "Нельзя удалить ваш последний собственный профиль"));
        }
        c.db.profiles.retain(|p| p.id != id);
        c.db.normalize();
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

#[tauri::command]
async fn switch_profile(core: State<'_, AppCore>, id: String) -> Res<StateView> {
    with_core(&core, move |c| {
        if c.db.profiles.iter().any(|p| p.id == id) {
            c.db.active_profile = id;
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
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::write(&dir, &changes, c.db.settings.protect_engine_ini)?;
        Ok(tweaks::read(Some(&dir)))
    })
    .await
}

/// Toggles the read-only protection and applies it to the current Engine.ini at once.
#[tauri::command]
async fn set_engine_ini_protection(core: State<'_, AppCore>, protect: bool) -> Res<tweaks::TweakState> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?;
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
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?;
        tweaks::restore(&dir)?;
        Ok(tweaks::read(Some(&dir)))
    })
    .await
}

#[tauri::command]
async fn export_engine_ini(core: State<'_, AppCore>, path: String) -> Res<()> {
    with_core(&core, move |c| {
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?;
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
        let dir = config_dir(c).ok_or_else(|| anyhow!(tr!("Konfigurationsordner unbekannt", "Config folder unknown", "Папка конфигурации неизвестна")))?;
        let entries = tweaks::import(&dir, Path::new(&path), replace, c.db.settings.protect_engine_ini)?;
        Ok(ImportOutcome { entries, state: tweaks::read(Some(&dir)) })
    })
    .await
}

// ---------------------------------------------------------------- nexus

fn api_key(core: &AppCore) -> Result<String> {
    core.lock().db.settings.nexus_api_key.clone().filter(|k| !k.trim().is_empty()).ok_or_else(|| {
        anyhow!(tr!("Kein Nexus-API-Schlüssel hinterlegt (Einstellungen → Nexus Mods).", "No Nexus API key set (Settings → Nexus Mods).", "Не задан API-ключ Nexus (Настройки → Nexus Mods)."))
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
    let entry = core.lock().db.find_mod(&id).cloned().ok_or_else(|| tr!("Mod nicht gefunden", "Mod not found", "Мод не найден"))?;
    let nref = entry.nexus.clone().ok_or_else(|| tr!("Mod ist nicht mit Nexus verknüpft", "Mod is not linked to Nexus", "Мод не связан с Nexus"))?;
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
        return Err(tr!("Dieser Link gehört zu einem anderen Spiel ({}).", "This link belongs to another game ({}).", "Эта ссылка относится к другой игре ({}).", link.game));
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
            notice(&app, "error", tr!("Download fehlgeschlagen: {msg}", "Download failed: {msg}", "Ошибка загрузки: {msg}", msg = msg));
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
    notice(app, "info", tr!("Download gestartet: {}", "Download started: {}", "Загрузка начата: {}", meta.name.clone().unwrap_or(file_name.clone())));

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
        .ok_or_else(|| anyhow!(tr!("Download nicht gefunden", "Download not found", "Загрузка не найдена")))?;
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
        tr!("{} aktualisiert", "{} updated", "{} обновлено", entry.name)
    } else {
        tr!("{} installiert", "{} installed", "{} установлено", entry.name)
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
        .ok_or_else(|| anyhow!(tr!("Nicht installiert", "Not installed", "Не установлено")))?;
        if enabled {
            c.db.leave_vanilla();
        }
        if let Some(pm) = c.db.profile_mut().mods.iter_mut().find(|m| m.id == id) {
            pm.enabled = enabled;
        }
        c.save()?;
        Ok(c.state_view())
    })
    .await
}

// ---------------------------------------------------------------- MCM / SaveGame settings

fn checked_save_path(path: &str) -> Result<PathBuf> {
    let dir = gvas::save_dir().ok_or_else(|| anyhow!(tr!("SaveGames-Ordner unbekannt", "SaveGames folder unknown", "Папка SaveGames неизвестна")))?.canonicalize()?;
    let p = PathBuf::from(path).canonicalize().context(tr!("Datei nicht gefunden", "File not found", "Файл не найден"))?;
    if !p.starts_with(&dir) || util::ext_lower(path) != "sav" {
        bail!(tr!("Nur .sav-Dateien im SaveGames-Ordner können bearbeitet werden", "Only .sav files in the SaveGames folder can be edited", "Можно редактировать только .sav-файлы в папке SaveGames"));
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
            bail!(tr!("Bitte das Spiel schließen – es überschreibt die Einstellungen sonst beim Beenden.", "Please close the game first – it would overwrite the settings when it exits.", "Сначала закройте игру — иначе она перезапишет настройки при выходе."));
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
    let profile = c.db.profile().clone();
    let library = c.mods_dir();
    for pm in &profile.mods {
        let Some(entry) = c.db.find_mod(&pm.id) else { continue };
        let files_dir = plan::mod_files_dir(&library, &pm.id);
        for f in layout::resolve(&files_dir, entry) {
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
                keybinds::scan_file(&text, &rel, &pm.id, &entry.name, pm.enabled, &mut out);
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
                bail!(tr!("Bitte das Spiel schließen, bevor MCM-Tasten geändert werden.", "Please close the game before changing MCM keys.", "Закройте игру перед изменением клавиш MCM."));
            }
            let p = checked_save_path(binding.file.as_deref().unwrap_or(""))?;
            gvas::apply_edits(&p, &[gvas::Edit { pointer: binding.style.clone(), value: serde_json::Value::String(key) }])?;
        } else {
            let id = binding.mod_id.as_deref().ok_or_else(|| anyhow!(tr!("Nicht änderbar", "Not editable", "Недоступно для редактирования")))?;
            let rel = binding.file.as_deref().ok_or_else(|| anyhow!(tr!("Nicht änderbar", "Not editable", "Недоступно для редактирования")))?;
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
            notice(app, "error", tr!("Die Nexus-Mods-Anbindung ist in dieser Version deaktiviert.", "Nexus Mods integration is disabled in this version.", "Интеграция с Nexus Mods отключена в этой версии."));
            return;
        }
        let core = app.state::<AppCore>().inner().clone();
        match nexus::parse_nxm(url) {
            Ok(link) if link.game == game::NEXUS_DOMAIN => start_download(app.clone(), core, link, None),
            Ok(link) => notice(app, "error", tr!("Dieser Link gehört zu einem anderen Spiel ({}).", "This link belongs to another game ({}).", "Эта ссылка относится к другой игре ({}).", link.game)),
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

fn load_headless_core() -> Result<Core> {
    let paths = Arc::new(Paths::new(portable_data_dir()));
    std::fs::create_dir_all(&paths.data)?;
    let (mut db, warnings) = persistence::load(&paths.data, &paths.mods)?;
    db.normalize();
    if db.settings.language != "auto" {
        i18n::set(&db.settings.language);
    }
    let deployment: Deployment = read_json(&paths.deployment)?;
    Ok(Core { paths, db, deployment, cache: PakCache::default(), nexus_user: None, recovery_warnings: warnings })
}

pub fn is_cli_invocation() -> bool {
    matches!(
        std::env::args().nth(1).as_deref(),
        Some("state" | "plan" | "apply" | "verify" | "doctor" | "overwrite" | "staging" | "mod" | "overlay" | "help" | "--help" | "-h")
    )
}

fn cli_usage() {
    println!(
        "S2MM headless CLI\n\
         \n\
         Usage:\n\
           s2mm state [--json]\n\
           s2mm plan [--json] [--mod <id>] [--limit <n>]\n\
           s2mm apply [--yes] [--json]\n\
           s2mm verify [--json]\n\
           s2mm doctor [--json]\n\
           s2mm overwrite list\n\
           s2mm overwrite import <game-relative path...>\n\
           s2mm overwrite sync <mod-id> [--path <overwrite path>]\n\
           s2mm overwrite create-mod <name>\n\
           s2mm overwrite clear\n\
           s2mm staging status [--json]\n\
           s2mm staging recover [--json]\n\
           s2mm mod list\n\
           s2mm mod enable <mod-id>\n\
           s2mm mod disable <mod-id>\n\
           s2mm overlay farm [--json]\n\
           s2mm overlay run -- <command> [args...]\n\
           s2mm overlay launch [--dry-run]\n\
           s2mm overlay session [--json]\n\
           s2mm overlay finish [--json]\n\
         \n\
         S2MM_DATA overrides the data directory.\n\
         Real apply requires --yes and refuses while the game is running.\n"
    );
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

    let mut core = load_headless_core()?;
    match command {
        "state" => {
            let profile = core.db.profile().clone();
            let enabled = profile.mods.iter().filter(|m| m.enabled).count();
            let unmanaged = core.game().map(|g| deploy::unmanaged(&g, &core.deployment).len()).unwrap_or(0);
            let value = serde_json::json!({
                "dataDir": core.paths.data,
                "game": core.db.settings.game_path,
                "platform": core.db.settings.platform,
                "profile": profile.id,
                "profileName": profile.name,
                "mods": core.db.mods.len(),
                "enabled": enabled,
                "deployedFiles": core.deployment.files.len(),
                "unmanaged": unmanaged,
            });
            json_or(json, value, || {
                println!("data:      {}", core.paths.data.display());
                println!("game:      {}", core.db.settings.game_path.as_deref().unwrap_or("-"));
                println!("platform:  {:?}", core.db.settings.platform);
                println!("profile:   {} ({})", profile.name, profile.id);
                println!("mods:      {} total, {} enabled", core.db.mods.len(), enabled);
                println!("deployed:  {} files", core.deployment.files.len());
                println!("unmanaged: {unmanaged}");
            });
        }
        "plan" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &g, &library, Some(&core.paths.overwrite));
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
        "apply" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &g, &library, Some(&core.paths.overwrite));
            let wanted: BTreeMap<String, &plan::PlannedFile> =
                plan.files.iter().map(|f| (f.target.to_lowercase(), f)).collect();
            let old: BTreeMap<String, &model::DeployedFile> =
                core.deployment.files.iter().map(|f| (f.target.to_lowercase(), f)).collect();
            let mut add = Vec::new();
            let mut remove = Vec::new();
            let mut replace = Vec::new();
            for (key, f) in &wanted {
                match old.get(key) {
                    None => add.push(f.target.clone()),
                    Some(o) => {
                        if o.source != f.src.to_string_lossy() || o.size != f.size || o.mtime != f.mtime {
                            replace.push(f.target.clone());
                        }
                    }
                }
            }
            for (key, f) in &old {
                if !wanted.contains_key(key) {
                    remove.push(f.target.clone());
                }
            }
            let dry = !args.iter().any(|a| a == "--yes");
            let value = serde_json::json!({
                "dryRun": dry,
                "planned": plan.files.len(),
                "add": add,
                "replace": replace,
                "remove": remove,
                "kept": plan.files.len().saturating_sub(add.len() + replace.len()),
            });
            if dry {
                json_or(json, value, || {
                    println!("dry run (add --yes to apply)");
                    println!("  planned: {}", plan.files.len());
                    println!("  add:     {}", add.len());
                    println!("  replace: {}", replace.len());
                    println!("  remove:  {}", remove.len());
                });
                return Ok(());
            }
            recover_active_staging_run(&core)?;
            let mut generated = capture_changed_generated(&mut core, &g, &library)?;
            generated.extend(adopt_unmanaged_generated(&mut core, &g, &library)?);
            let plan = plan::build_with_overwrite(&core.db, &g, &library, Some(&core.paths.overwrite));
            let result = deploy::apply(&g, &plan, &core.deployment, &core.paths.backups, core.db.settings.use_hardlinks)?;
            core.deployment = result.deployment;
            write_json(&core.paths.deployment, &core.deployment)?;
            #[cfg(not(windows))]
            sync_lutris_overrides(&mut core, &g, &plan);
            println!(
                "applied: {} placed, {} removed, {} kept{}",
                result.placed,
                result.removed,
                result.kept,
                if generated.is_empty() { String::new() } else { format!(", generated: {}", generated.join(", ")) }
            );
        }
        "verify" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &g, &library, Some(&core.paths.overwrite));
            let mut missing = Vec::new();
            let mut changed = Vec::new();
            let mut runtime_changed = Vec::new();
            for f in &core.deployment.files {
                let path = g.abs(&f.target);
                match std::fs::metadata(&path) {
                    Err(_) => missing.push(f.target.clone()),
                    Ok(meta) if meta.len() != f.size => {
                        let lower = f.target.to_lowercase();
                        if lower.ends_with(".cfg") || lower.ends_with(".ini") || lower.ends_with(".log") || lower.ends_with(".sav") || lower.ends_with(".txt") {
                            runtime_changed.push(f.target.clone());
                        } else {
                            changed.push(f.target.clone());
                        }
                    }
                    Ok(_) => {}
                }
            }
            let deployed: BTreeSet<String> = core.deployment.files.iter().map(|f| f.target.to_lowercase()).collect();
            let pending: Vec<_> = plan.files.iter().filter(|f| !deployed.contains(&f.target.to_lowercase())).map(|f| f.target.clone()).collect();
            let unmanaged = deploy::unmanaged(&g, &core.deployment);
            let value = serde_json::json!({
                "missing": missing,
                "changed": changed,
                "runtimeChanged": runtime_changed,
                "pending": pending,
                "unmanaged": unmanaged,
            });
            json_or(json, value, || {
                println!("missing:   {}", missing.len());
                println!("changed:   {}", changed.len());
                println!("runtime:   {}", runtime_changed.len());
                println!("pending:   {}", pending.len());
                println!("unmanaged: {}", unmanaged.len());
                for p in missing.iter().take(20) {
                    println!("  missing {p}");
                }
                for p in changed.iter().take(20) {
                    println!("  changed {p}");
                }
                for p in runtime_changed.iter().take(20) {
                    println!("  runtime {p}");
                }
                for p in pending.iter().take(20) {
                    println!("  pending {p}");
                }
                for p in unmanaged.iter().take(20) {
                    println!("  unmanaged {p}");
                }
            });
            if !missing.is_empty() || !changed.is_empty() {
                bail!("deployment is not clean ({} missing, {} changed)", missing.len(), changed.len());
            }
        }
        "doctor" => {
            let g = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &g, &library, Some(&core.paths.overwrite));
            let conflicts = plan::conflicts(&plan, &mut core.cache);
            let unmanaged = deploy::unmanaged(&g, &core.deployment);
            let obsolete: Vec<_> = plan
                .per_mod
                .iter()
                .filter(|(_, info)| info.fully_overwritten)
                .map(|(id, _)| core.db.find_mod(id).map(|m| m.name.clone()).unwrap_or_else(|| id.clone()))
                .collect();
            let s2mm = core.db.mods.iter().any(|m| m.name.starts_with("S2MM (Stalker 2 Mod Menu)") && core.db.profile().mods.iter().any(|p| p.id == m.id && p.enabled));
            let mcm = core.db.mods.iter().any(|m| m.name == "Mod Configuration Menu" && core.db.profile().mods.iter().any(|p| p.id == m.id && p.enabled));
            let mr_log = g.abs(&format!("{}/ue4ss/Mods/MagazinesRechamberedNative/MagazinesRechambered.log", g.binaries_dir));
            let mr_problems: Vec<String> = std::fs::read_to_string(&mr_log)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.contains("PROBLEM") || l.contains("safety switch"))
                .map(|l| l.to_string())
                .collect();
            let value = serde_json::json!({
                "game": g.path,
                "pending": plan.fingerprint != core.deployment.fingerprint,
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
                println!("pending:     {}", plan.fingerprint != core.deployment.fingerprint);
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
        "staging" => {
            let staging = staging::state::Staging::new(&core.paths.data, &core.paths.overwrite);
            let sub = args.get(1).map(String::as_str).unwrap_or("status");
            match sub {
                "status" => {
                    let status = staging.status()?;
                    let value = serde_json::to_value(&status)?;
                    json_or(json, value, || {
                        println!("staging:  {}", if status.running { "running" } else { "idle" });
                        if status.stale_lock {
                            println!("lock:     stale");
                        }
                        if let Some(run) = &status.run {
                            println!("game:     {}", run.game_path);
                            println!("started:  {}", run.started_at);
                            println!("manifest: {} files", run.manifest_files);
                            println!("baseline: {} files", run.baseline_files);
                        } else {
                            println!("manifest: {} files", status.manifest_files);
                            println!("baseline: {} files", status.baseline_files);
                        }
                    });
                }
                "recover" => {
                    let had_run = staging.status()?.running;
                    let outcome = staging.recover_pending()?;
                    if had_run {
                        core.deployment = Deployment::default();
                        write_json(&core.paths.deployment, &core.deployment)?;
                    }
                    let value = serde_json::to_value(&outcome)?;
                    json_or(json, value, || {
                        println!("actions:   {}", outcome.actions);
                        println!("removed:   {}", outcome.removed);
                        println!("restored:  {}", outcome.restored);
                        println!("overwrite: {}", outcome.moved_to_overwrite);
                        println!("captured:  {}", outcome.captured);
                        println!("left:      {}", outcome.left_alone);
                        println!("dirs:      {}", outcome.removed_dirs);
                        for moved in &outcome.overwrite {
                            println!("  {} -> {}", moved.source, moved.target);
                        }
                    });
                }
                _ => bail!("unknown staging command: {sub}"),
            }
        }
        "mod" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let mut rows = Vec::new();
                    for pm in &core.db.profile().mods {
                        if let Some(entry) = core.db.find_mod(&pm.id) {
                            rows.push(serde_json::json!({
                                "id": entry.id,
                                "name": entry.name,
                                "enabled": pm.enabled,
                            }));
                        }
                    }
                    json_or(json, serde_json::json!({ "mods": rows }), || {
                        for pm in &core.db.profile().mods {
                            if let Some(entry) = core.db.find_mod(&pm.id) {
                                println!("{} {:5} {}", if pm.enabled { "+" } else { "-" }, &entry.id[..entry.id.len().min(8)], entry.name);
                            }
                        }
                    });
                }
                "enable" | "disable" => {
                    let Some(id) = args.get(2) else {
                        bail!("usage: mod enable|disable <mod-id>");
                    };
                    let enabled = sub == "enable";
                    let Some(pm) = core.db.profile_mut().mods.iter_mut().find(|m| &m.id == id) else {
                        bail!("mod not in active profile: {id}");
                    };
                    pm.enabled = enabled;
                    core.save()?;
                    println!("{} {}", if enabled { "enabled" } else { "disabled" }, id);
                }
                _ => bail!("unknown mod command: {sub}"),
            }
        }
        "overlay" => {
            let game = core.require_game()?;
            let library = core.mods_dir();
            let plan = plan::build_with_overwrite(&core.db, &game, &library, Some(&core.paths.overwrite));
            let specs = overlay::specs_from_plan(&plan, &core.db);
            let layers = overlay::build_layers(&specs, &overlay::layers_root(&core.paths.data))?;
            let sub = args.get(1).map(String::as_str).unwrap_or("farm");
            match sub {
                "farm" => {
                    let value = serde_json::json!({
                        "game": game.path,
                        "upper": core.paths.overwrite,
                        "layers": layers,
                    });
                    json_or(json, value, || {
                        print!("{}", overlay::describe(&layers, Path::new(&game.path), &core.paths.overwrite));
                    });
                }
                "run" => {
                    let argv: Vec<String> = match args.iter().position(|arg| arg == "--") {
                        Some(index) => args[index + 1..].to_vec(),
                        None => bail!("usage: s2mm overlay run -- <command> [args...]"),
                    };
                    if argv.is_empty() {
                        bail!("usage: s2mm overlay run -- <command> [args...]");
                    }
                    #[cfg(not(target_os = "linux"))]
                    bail!("overlay is only supported on Linux");
                    #[cfg(target_os = "linux")]
                    {
                        std::fs::create_dir_all(&core.paths.overwrite)?;
                        overlay::reap_work(&core.paths.data, None);
                        let session = new_overlay_session(&core, &game, &plan, &layers, "cli")?;
                        let spec = overlay::ExecSpec {
                            game: session.game.clone(),
                            upper: session.upper.clone(),
                            work: session.work.clone(),
                            layers: session.layers.clone(),
                            cwd: game.path.clone(),
                            argv,
                            env: Vec::new(),
                            mounts: session.mounts.clone(),
                        };
                        session.save(&core.paths.data)?;
                        println!("{}", overlay::describe(&layers, Path::new(&game.path), &core.paths.overwrite));
                        let status = overlay::ns::execute(&spec)?;
                        println!("overlay session saved; run `s2mm overlay finish` to write configs back");
                        if !status.success() {
                            bail!("command exited with {status}");
                        }
                    }
                }
                "launch" => {
                    // Builds the same direct umu/Proton spec the app uses for a Run.
                    let dry_run = args.iter().any(|arg| arg == "--dry-run");
                    #[cfg(not(target_os = "linux"))]
                    bail!("overlay launch is only supported on Linux");
                    #[cfg(target_os = "linux")]
                    {
                        let runtime = lutris::runtime_for_root(&game.root())?
                            .ok_or_else(|| anyhow!("no Lutris runtime for this game"))?;
                        if dry_run {
                            let exe_dir = overlay_exe_dir(&game);
                            let (mounts, _) = overlay::plan_layout(&plan, exe_dir.as_deref());
                            let session = overlay::session::OverlaySession {
                                game: game.path.clone(),
                                upper: core.paths.overwrite.to_string_lossy().into_owned(),
                                work: String::new(),
                                layers: layers.iter().map(|layer| layer.dir.to_string_lossy().into_owned()).collect(),
                                started_at: now(),
                                origins: overlay::session::origins_from_plan(&plan),
                                upper_before: Default::default(),
                                mounts,
                                deployed: vec![],
                            };
                            let spec = direct_spec(&session, &runtime, &game, &plan)?;
                            println!("{}", serde_json::to_string_pretty(&spec)?);
                            return Ok(());
                        }
                        std::fs::create_dir_all(&core.paths.overwrite)?;
                        let session = new_overlay_session(&core, &game, &plan, &layers, "cli")?;
                        let spec = direct_spec(&session, &runtime, &game, &plan)?;
                        session.save(&core.paths.data)?;
                        println!("{}", overlay::describe(&layers, Path::new(&game.path), &core.paths.overwrite));
                        let status = overlay::ns::execute(&spec)?;
                        overlay::session::finish(&core.paths.data, &core.paths.overwrite)?;
                        if !status.success() {
                            bail!("command exited with {status}");
                        }
                    }
                }
                "session" => {
                    match overlay::session::OverlaySession::load(&core.paths.data)? {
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
                        None => println!("no overlay session"),
                    }
                }
                "finish" => {
                    let report = overlay::session::finish(&core.paths.data, &core.paths.overwrite)?;
                    let value = serde_json::to_value(&report)?;
                    json_or(json, value, || {
                        println!("captured: {}", report.captured);
                        println!("kept:     {}", report.kept);
                        println!("removed:  {}", report.removed);
                    });
                }
                _ => bail!("usage: s2mm overlay farm|run|launch|session|finish"),
            }
        }
        _ => cli_usage(),
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("overlay-session-exec") {
        if let Err(error) = overlay::launch::exec_session() {
            eprintln!("overlay session exec: {error:#}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if overlay::ns::is_exec_invocation() {
        if let Err(error) = overlay::ns::exec_from_env() {
            eprintln!("overlay exec: {error:#}");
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
            if db.settings.game_path.is_none() {
                if let Some(first) = game::detect_installs().into_iter().next() {
                    db.settings.game_path = Some(first.path);
                    db.settings.platform = first.platform;
                }
            }
            let mut deployment: Deployment = read_json(&paths.deployment)?;
            // Mode C: a crash during a previous staging run leaves a manifest and
            // baseline behind. Restore the game before the UI offers another run.
            let staging = staging::state::Staging::new(&paths.data, &paths.overwrite);
            let had_run = staging.status().map(|status| status.running).unwrap_or(false);
            match staging.recover_pending() {
                Ok(outcome) => {
                    if had_run {
                        // The game folder is clean after recovery; do not reuse
                        // stale backup paths or keep the deployment marked applied.
                        deployment = Deployment::default();
                        write_json(&paths.deployment, &deployment)?;
                    }
                    if outcome.actions > 0 {
                        recovery_warnings.push(tr!(
                            "Staging-Wiederherstellung: {removed} entfernt, {restored} wiederhergestellt, {moved} nach Overwrite, {dirs} Ordner aufgeräumt.",
                            "Staging recovery: {removed} removed, {restored} restored, {moved} moved to Overwrite, {dirs} folders cleaned.",
                            "Восстановление staging: удалено {removed}, восстановлено {restored}, перемещено в Overwrite {moved}, очищено папок {dirs}.",
                            removed = outcome.removed,
                            restored = outcome.restored,
                            moved = outcome.moved_to_overwrite,
                            dirs = outcome.removed_dirs
                        ));
                    }
                }
                Err(e) => recovery_warnings.push(tr!(
                    "Staging-Wiederherstellung fehlgeschlagen: {e:#}",
                    "Staging recovery failed: {e:#}",
                    "Не удалось восстановить staging: {e:#}",
                    e = e
                )),
            }
            match nxm_startup_action(nexus::ENABLED, db.settings.nxm_handler) {
                NxmStartup::Register => {
                    // Refresh the desktop entry too: the AppImage path can change
                    // between versions or rebuilds.
                    match nexus::set_protocol_handler(true, db.settings.nxm_previous.as_deref()) {
                        Ok(Some(previous)) => db.settings.nxm_previous = Some(previous),
                        Ok(None) => {}
                        Err(e) => recovery_warnings.push(tr!(
                            "nxm://-Handler konnte nicht registriert werden: {e:#}",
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
                        "Download-Verlauf konnte nicht gespeichert werden: {e:#}",
                        "Could not save download history: {e:#}",
                        "Не удалось сохранить историю загрузок: {e:#}",
                        e = e
                    ));
                }
            }
            let check_updates = nexus::ENABLED && db.settings.check_updates_on_start && db.settings.nexus_api_key.is_some();
            let core = Core { paths: paths.clone(), db, deployment, cache: PakCache::default(), nexus_user: None, recovery_warnings };
            let _ = app.asset_protocol_scope().allow_directory(core.mods_dir(), true);
            core.save()?;
            let app_core = AppCore {
                core: Arc::new(Mutex::new(core)),
                paths,
                downloads: Arc::new(Mutex::new(downloads)),
                staging_watch: Arc::new(AtomicBool::new(false)),
                stop_requested: Arc::new(AtomicBool::new(false)),
            };
            app.manage(app_core.clone());

            let handle = app.handle().clone();
            let args: Vec<String> = std::env::args().collect();
            tauri::async_runtime::spawn(async move {
                forward_nxm(&handle, &args);
                if check_updates {
                    match check_updates_inner(&app_core, None).await {
                        Ok(n) if n > 0 => notice(&handle, "info", tr!("{n} Mod-Update(s) auf Nexus verfügbar", "{n} mod update(s) available on Nexus", "Доступно обновлений модов на Nexus: {n}", n = n)),
                        Ok(_) => {}
                        Err(e) => notice(&handle, "error", tr!("Update-Prüfung: {e:#}", "Update check: {e:#}", "Проверка обновлений: {e:#}", e = e)),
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
            reorder_mods,
            autosort_preview,
            set_selection,
            update_mod,
            apply,
            attach_generated,
            adopt_generated,
            overwrite_list,
            overwrite_import,
            overwrite_sync,
            overwrite_create_mod,
            overwrite_clear,
            purge,
            restore_vanilla,
            finish_first_run,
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

    #[cfg(target_os = "linux")]
    #[test]
    fn host_mount_point_is_an_existing_ancestor() {
        let temp = std::env::temp_dir().join("s2mm-mount-point-test");
        std::fs::create_dir_all(&temp).unwrap();
        let mount = host_mount_point(&temp).expect("a mount point exists above /tmp");
        assert!(temp.starts_with(&mount), "{} !in {}", temp.display(), mount.display());
        assert_eq!(unescape_mountinfo(r"/mnt/data\040disk"), "/mnt/data disk");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn dll_overrides_are_grouped_by_value() {
        let overrides = BTreeMap::from([
            ("dwmapi".to_string(), "n,b".to_string()),
            ("version".to_string(), "n,b".to_string()),
            ("winmm".to_string(), "b".to_string()),
            ("ignored".to_string(), String::new()),
        ]);
        let text = format_dll_overrides(&overrides);
        assert!(text.contains("dwmapi,version=n,b"), "{text}");
        assert!(text.contains("winmm=b"), "{text}");
        assert!(!text.contains("ignored"), "{text}");
    }

    fn core_with_library(data: &Path) -> Core {
        Core {
            paths: Arc::new(Paths::new(data.to_path_buf())),
            db: Db::default(),
            deployment: Deployment::default(),
            cache: PakCache::default(),
            nexus_user: None,
            recovery_warnings: Vec::new(),
        }
    }

    #[test]
    fn clearing_deployment_after_finish_resets_memory_and_file() {
        let data = std::env::temp_dir().join(format!("s2mm-clear-deployment-{}", uuid::Uuid::new_v4()));
        let game = data.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let staging = staging::state::Staging::new(&data, &data.join("overwrite"));
        let deployment = Deployment { game_path: game.to_string_lossy().into_owned(), ..Deployment::default() };
        staging.begin_run(&game, &plan::Plan::default(), &deployment).unwrap();
        staging.finish_run(&game).unwrap();

        let mut core = core_with_library(&data);
        core.deployment = Deployment {
            game_path: game.to_string_lossy().into_owned(),
            fingerprint: "old".into(),
            applied_at: 123,
            ..Deployment::default()
        };
        write_json(&core.paths.deployment, &core.deployment).unwrap();

        clear_deployment(&mut core).unwrap();
        assert!(core.deployment.files.is_empty());
        assert!(core.deployment.fingerprint.is_empty());
        let on_disk: Deployment = read_json(&core.paths.deployment).unwrap();
        assert!(on_disk.files.is_empty());
        assert!(on_disk.fingerprint.is_empty());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn moves_library_to_new_folder() {
        let data = std::env::temp_dir().join(format!("s2mm-library-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(data.join("mods/mod1/files")).unwrap();
        std::fs::write(data.join("mods/mod1/files/Mod_P.pak"), b"content").unwrap();
        let core = core_with_library(&data);
        let target = data.join("new-library");
        migrate_library(&core, &target).unwrap();
        assert_eq!(std::fs::read(target.join("mod1/files/Mod_P.pak")).unwrap(), b"content");
        assert!(!data.join("mods/mod1").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn rejects_non_empty_target() {
        let data = std::env::temp_dir().join(format!("s2mm-library-full-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(data.join("mods/mod1/files")).unwrap();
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
}
