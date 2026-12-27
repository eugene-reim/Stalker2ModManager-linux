//! Persistent mode-C run state, execution and crash recovery.

use super::manifest::Manifest;
use super::recovery::{recovery_plan_with_known_baseline, RecoveryAction, RecoveryPlan};
use super::snapshot::{snapshot, Snapshot, SnapshotEntry, SnapshotOptions};
use crate::model::Deployment;
use crate::plan::{Plan, OVERWRITE_MOD_ID};
use crate::tr;
use crate::util::{file_meta, join_rel, move_path, now, read_json, rel_path, write_json};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub(crate) const RUN_STATE_VERSION: u32 = 1;

/// Directories that are scanned for empty leftovers after a run.
const CLEANUP_ROOTS: [&str; 3] = [
    "Stalker2/Content/Paks/~mods",
    "Stalker2/Mods",
    "Stalker2/Binaries/Win64/ue4ss/Mods",
];

/// Structural roots that must never be removed, even when empty.
const PROTECTED_DIRS: [&str; 9] = [
    "Stalker2",
    "Stalker2/Content",
    "Stalker2/Content/Paks",
    "Stalker2/Content/Paks/~mods",
    "Stalker2/Mods",
    "Stalker2/Binaries",
    "Stalker2/Binaries/Win64",
    "Stalker2/Binaries/Win64/ue4ss",
    "Stalker2/Binaries/Win64/ue4ss/Mods",
];

#[derive(Clone, Debug)]
pub struct StagingPaths {
    pub root: PathBuf,
    pub run: PathBuf,
    pub baseline: PathBuf,
    pub manifest: PathBuf,
    pub lock: PathBuf,
}

impl StagingPaths {
    pub fn new(data: &Path) -> Self {
        let root = data.join("staging");
        StagingPaths {
            run: root.join("run.json"),
            baseline: root.join("baseline.json"),
            manifest: root.join("manifest.json"),
            lock: root.join("lock"),
            root,
        }
    }
}

fn run_state_version() -> u32 {
    RUN_STATE_VERSION
}

/// What an S2MM-owned staging run launched.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RunKind {
    #[default]
    Game,
    Tool,
}

/// How a run exposes the mods: a physical deployment (mode C) or the VFS.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RunMode {
    #[default]
    Deploy,
    Vfs,
}

/// A deployment session that has been started but not finished.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    #[serde(default = "run_state_version")]
    pub version: u32,
    pub game_path: String,
    pub fingerprint: String,
    pub started_at: u64,
    pub baseline_files: usize,
    pub manifest_files: usize,
    /// Game-relative folders that did not exist before the deployment and may be
    /// removed again when they are empty.
    pub created_dirs: Vec<String>,
    /// Game or external tool. Older run files default to a game run.
    #[serde(default)]
    pub kind: RunKind,
    #[serde(default)]
    pub tool_id: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    /// Process id from older run files. It is not proof of process ownership.
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_scope: Option<String>,
    #[serde(default)]
    pub process_started_at: u64,
    /// Physical deployment or per-process VFS.
    #[serde(default)]
    pub mode: RunMode,
}

impl Default for RunState {
    fn default() -> Self {
        RunState {
            version: RUN_STATE_VERSION,
            game_path: String::new(),
            fingerprint: String::new(),
            started_at: 0,
            baseline_files: 0,
            manifest_files: 0,
            created_dirs: Vec::new(),
            kind: RunKind::Game,
            tool_id: None,
            tool_name: None,
            pid: None,
            process_token: None,
            process_scope: None,
            process_started_at: 0,
            mode: RunMode::Deploy,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LockInfo {
    pid: u32,
    started_at: u64,
    game_path: String,
}

/// Typed refusal to start a second staging run.
#[derive(Debug)]
pub enum BeginRunError {
    AlreadyRunning { lock: PathBuf, run: PathBuf },
    Staging(anyhow::Error),
}

impl fmt::Display for BeginRunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BeginRunError::AlreadyRunning { .. } => write!(
                f,
                "a staging run is already active; run `s2mm vfs finish` first"
            ),
            BeginRunError::Staging(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for BeginRunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BeginRunError::AlreadyRunning { .. } => None,
            BeginRunError::Staging(error) => Some(error.as_ref()),
        }
    }
}

impl From<anyhow::Error> for BeginRunError {
    fn from(error: anyhow::Error) -> Self {
        BeginRunError::Staging(error)
    }
}

impl From<std::io::Error> for BeginRunError {
    fn from(error: std::io::Error) -> Self {
        BeginRunError::Staging(error.into())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartedRun {
    pub state: RunState,
}

/// One file that was captured from the game into Overwrite.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverwriteMove {
    /// Original game-relative path.
    pub source: String,
    /// Path relative to the Overwrite layer (may include a conflict suffix).
    pub target: String,
    /// A different name was chosen because the target already existed.
    pub renamed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryOutcome {
    pub game_path: String,
    pub actions: usize,
    pub removed: usize,
    pub restored: usize,
    pub moved_to_overwrite: usize,
    pub left_alone: usize,
    pub removed_dirs: usize,
    /// Runtime config files copied into Overwrite before recovery.
    #[serde(default)]
    pub captured: usize,
    pub overwrite: Vec<OverwriteMove>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StagingStatus {
    pub running: bool,
    /// A lock or run file is present, but no usable run state was found.
    pub stale_lock: bool,
    pub run: Option<RunState>,
    pub manifest_files: usize,
    pub baseline_files: usize,
}

/// UI-facing run state. Only `Owned` may be stopped by S2MM.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RunView {
    None,
    Owned {
        label: String,
        started_at: u64,
        owned: bool,
        run_kind: RunKind,
        tool_id: Option<String>,
        pid: Option<u32>,
        alive: bool,
    },
    External {
        label: String,
    },
}

/// Classifies a persisted run plus current process liveness for the top bar.
pub fn classify_run(state: Option<&RunState>, game_running: bool, process_group_alive: bool) -> RunView {
    let Some(state) = state else {
        return if game_running {
            RunView::External { label: "Stalker 2".into() }
        } else {
            RunView::None
        };
    };
    if state.is_steam_dispatch() {
        return if game_running || state.steam_start_pending() {
            RunView::External { label: "Stalker 2".into() }
        } else {
            RunView::None
        };
    }
    let (label, alive) = match state.kind {
        RunKind::Game => ("Stalker 2".to_string(), game_running || process_group_alive),
        RunKind::Tool => (state.tool_name.clone().unwrap_or_else(|| "Tool".into()), process_group_alive),
    };
    RunView::Owned {
        label,
        started_at: if state.process_started_at > 0 { state.process_started_at } else { state.started_at },
        owned: true,
        run_kind: state.kind,
        tool_id: state.tool_id.clone(),
        pid: state.pid,
        alive,
    }
}

impl RunState {
    pub(crate) fn is_steam_dispatch(&self) -> bool {
        self.kind == RunKind::Game && self.process_started_at != 0
            && self.process_scope.is_none() && self.process_token.is_none() && self.pid.is_none()
    }

    fn steam_start_pending(&self) -> bool {
        self.is_steam_dispatch()
            && now().saturating_sub(self.process_started_at) < super::launch::WaitTiming::default().grace.as_secs()
    }

    fn ensure_steam_start_finished(&self) -> Result<()> {
        if self.steam_start_pending() {
            bail!(tr!(
                "Steam is still starting the game. Try again shortly.",
                "Steam ещё запускает игру. Повторите попытку чуть позже."
            ));
        }
        Ok(())
    }
}

/// Context for one S2MM data directory/Overwrite layer.
pub struct Staging {
    pub paths: StagingPaths,
    data: PathBuf,
    overwrite: PathBuf,
}

pub(crate) struct OperationLock(std::fs::File);

impl Drop for OperationLock {
    fn drop(&mut self) {
        // A concurrent fork may still have the close-on-exec descriptor.
        // Release the flock immediately; this guard is never handed to a child.
        let _ = self.0.unlock();
    }
}

struct RunLock {
    file: std::fs::File,
    handed_off: bool,
}

impl Drop for RunLock {
    fn drop(&mut self) {
        // Only a successful scope launch needs the child to retain this lock.
        if !self.handed_off {
            let _ = self.file.unlock();
        }
    }
}

impl Staging {
    pub fn new(data: &Path, overwrite: &Path) -> Self {
        Staging {
            paths: StagingPaths::new(data),
            data: data.to_path_buf(),
            overwrite: overwrite.to_path_buf(),
        }
    }

    /// Serializes preparation, launch dispatch and recovery across app/CLI instances.
    /// This inode stays in place even when there is no run to recover.
    pub(crate) fn lock_operation(&self) -> Result<OperationLock> {
        std::fs::create_dir_all(&self.paths.root)?;
        let lock = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.paths.root.join("operation.lock"))?;
        lock.try_lock().with_context(|| tr!(
            "Another S2MM operation is preparing or recovering staging. Try again.",
            "Другая операция S2MM готовит или восстанавливает staging. Повторите попытку."
        ))?;
        Ok(OperationLock(lock))
    }

    /// Takes the pre-deployment baseline, writes the manifest and takes the lock.
    pub fn begin_run(
        &self,
        game_path: &Path,
        plan: &Plan,
        deployment: &Deployment,
    ) -> std::result::Result<StartedRun, BeginRunError> {
        if self.paths.run.exists() || self.paths.lock.exists() {
            return Err(BeginRunError::AlreadyRunning {
                lock: self.paths.lock.clone(),
                run: self.paths.run.clone(),
            });
        }
        if !game_path.is_dir() {
            return Err(BeginRunError::Staging(anyhow!(tr!(
                "Game folder {} does not exist",
                "Папка игры {} не существует",
                game_path.display()
            ))));
        }
        if !deployment.game_path.is_empty() && !same_path(Path::new(&deployment.game_path), game_path) {
            return Err(BeginRunError::Staging(anyhow!(tr!(
                "Deployment belongs to a different game folder: {}",
                "Развёртывание относится к другой папке игры: {}",
                deployment.game_path
            ))));
        }
        self.begin_run_inner(game_path, plan, deployment)
    }

    fn begin_run_inner(
        &self,
        game_path: &Path,
        plan: &Plan,
        deployment: &Deployment,
    ) -> std::result::Result<StartedRun, BeginRunError> {
        std::fs::create_dir_all(&self.paths.root).map_err(BeginRunError::from)?;
        let lock_info = LockInfo {
            pid: std::process::id(),
            started_at: now(),
            game_path: game_path.to_string_lossy().into_owned(),
        };
        let mut lock = match std::fs::OpenOptions::new().write(true).create_new(true).open(&self.paths.lock) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(BeginRunError::AlreadyRunning {
                    lock: self.paths.lock.clone(),
                    run: self.paths.run.clone(),
                })
            }
            Err(error) => return Err(BeginRunError::Staging(error.into())),
        };
        if let Err(error) = (|| -> Result<()> {
            lock.write_all(&serde_json::to_vec_pretty(&lock_info)?)?;
            lock.sync_all()?;
            Ok(())
        })() {
            drop(lock);
            let _ = std::fs::remove_file(&self.paths.lock);
            return Err(BeginRunError::Staging(error));
        }
        drop(lock);

        let result = (|| -> Result<StartedRun> {
            let baseline = snapshot(game_path, &self.snapshot_options())?;
            let mut manifest = Manifest::from_plan_and_deployment(plan, deployment);
            manifest.game_path = game_path.to_string_lossy().into_owned();
            let state = RunState {
                version: RUN_STATE_VERSION,
                game_path: game_path.to_string_lossy().into_owned(),
                fingerprint: plan.fingerprint.clone(),
                started_at: now(),
                baseline_files: baseline.files.len(),
                manifest_files: manifest.files.len(),
                created_dirs: created_dirs(game_path, plan, deployment),
                kind: RunKind::Game,
                tool_id: None,
                tool_name: None,
                pid: None,
                process_token: None,
                process_scope: None,
                process_started_at: 0,
                mode: RunMode::Deploy,
            };
            write_json(&self.paths.baseline, &baseline)?;
            manifest.save(&self.paths.manifest)?;
            write_json(&self.paths.run, &state)?;
            Ok(StartedRun { state })
        })();
        if result.is_err() {
            let _ = self.clear_run_state();
        }
        result.map_err(BeginRunError::Staging)
    }

    /// Updates the manifest after `deploy::apply` so backups created during this
    /// run are recorded. The baseline and created-directory list stay unchanged.
    pub fn record_deployment(&self, game_path: &Path, plan: &Plan, deployment: &Deployment) -> Result<()> {
        let Some(mut state) = self.load_run_state()? else {
            bail!(tr!("No staging run is active", "Нет активного staging-запуска"));
        };
        if !state.game_path.is_empty() && !same_path(Path::new(&state.game_path), game_path) {
            bail!(tr!(
                "Staging run belongs to a different game folder: {}",
                "Staging-запуск относится к другой папке игры: {}",
                state.game_path
            ));
        }
        let mut manifest = Manifest::from_plan_and_deployment(plan, deployment);
        manifest.game_path = game_path.to_string_lossy().into_owned();
        // The deploy step may copy instead of hardlink, so plan metadata can differ
        // from the file actually on disk. Record the on-disk values to avoid
        // treating every copied config as a runtime change.
        for file in &mut manifest.files {
            let (size, mtime) = file_meta(&join_rel(game_path, &file.target));
            if size > 0 {
                file.size = size;
                file.mtime = mtime;
            }
        }
        manifest.save(&self.paths.manifest)?;
        state.fingerprint = plan.fingerprint.clone();
        state.manifest_files = manifest.files.len();
        write_json(&self.paths.run, &state)?;
        Ok(())
    }

    /// Validates ownership and recovers leftover state before planning an Apply.
    /// The hook can capture deployed files after validation, before recovery removes them.
    pub(crate) fn prepare_apply_locked(
        &self,
        before_restore: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<bool> {
        self.prepare_apply_locked_with(default_game_running, before_restore)
    }

    fn prepare_apply_locked_with(
        &self,
        is_game_running: impl Fn() -> bool,
        before_restore: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<bool> {
        let pending = self.load_run_state()?.is_some();
        if !pending {
            ensure_game_stopped_with(is_game_running())?;
        }
        self.recover_pending_locked_with(is_game_running, before_restore)?;
        Ok(pending)
    }

    /// Takes the run lock for a VFS run. No baseline/manifest: the real game
    /// folder is never modified, so there is nothing to restore.
    pub fn begin_vfs(&self, game_path: &Path) -> Result<()> {
        if self.paths.run.exists() || self.paths.lock.exists() {
            bail!(tr!(
                "An S2MM-owned process is already running. Stop it first.",
                "Уже запущен процесс S2MM. Сначала остановите его."
            ));
        }
        if !game_path.is_dir() {
            bail!(tr!(
                "Game folder {} does not exist",
                "Папка игры {} не существует",
                game_path.display()
            ));
        }
        std::fs::create_dir_all(&self.paths.root)?;
        let lock_info = LockInfo {
            pid: std::process::id(),
            started_at: now(),
            game_path: game_path.to_string_lossy().into_owned(),
        };
        let mut lock = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.paths.lock)
            .context(tr!("Creating lock", "Создание блокировки"))?;
        let state = RunState {
            game_path: game_path.to_string_lossy().into_owned(),
            started_at: now(),
            mode: RunMode::Vfs,
            ..RunState::default()
        };
        if let Err(error) = (|| -> Result<()> {
            lock.write_all(&serde_json::to_vec_pretty(&lock_info)?)?;
            lock.sync_all()?;
            write_json(&self.paths.run, &state)?;
            Ok(())
        })() {
            drop(lock);
            let _ = std::fs::remove_file(&self.paths.lock);
            return Err(error);
        }
        Ok(())
    }

    fn clear_vfs_state(&self) -> Result<()> {
        for path in [&self.paths.run, &self.paths.lock] {
            if path.exists() {
                std::fs::remove_file(path).with_context(|| format!("remove {}", path.display()))?;
            }
        }
        Ok(())
    }

    /// Records an unowned Steam launch (or a legacy PID when reading old runs).
    pub fn record_session(
        &self,
        kind: RunKind,
        tool_id: Option<String>,
        tool_name: Option<String>,
        pid: Option<u32>,
    ) -> Result<()> {
        let Some(mut state) = self.load_run_state()? else {
            bail!(tr!("No staging run is active", "Нет активного staging-запуска"));
        };
        state.kind = kind;
        state.tool_id = tool_id;
        state.tool_name = tool_name;
        state.pid = pid;
        state.process_started_at = now();
        write_json(&self.paths.run, &state)?;
        Ok(())
    }

    pub fn spawn_session(
        &self,
        command: Command,
        kind: RunKind,
        tool_id: Option<String>,
        tool_name: Option<String>,
    ) -> Result<Child> {
        let mut lock = self.lock_run()?.context("no staging lock for launch")?;
        let Some(mut state) = self.load_run_state()? else {
            bail!(tr!("No staging run is active", "Нет активного staging-запуска"));
        };
        let scope = format!("s2mm-run-{}.scope", uuid::Uuid::new_v4().simple());
        state.kind = kind;
        state.tool_id = tool_id;
        state.tool_name = tool_name;
        state.pid = None;
        state.process_token = None;
        state.process_scope = Some(scope.clone());
        state.process_started_at = now();
        write_json(&self.paths.run, &state)?;

        #[cfg(not(test))]
        let executable = std::env::current_exe()?;
        #[cfg(test)]
        let executable = PathBuf::from(std::env::var_os("S2MM_TEST_BINARY").context("set S2MM_TEST_BINARY to the built S2MM executable")?);
        let child = super::scope::spawn(&scope, &executable, &command, &lock.file, kind == RunKind::Tool)?;
        lock.handed_off = true;
        Ok(child)
    }

    fn lock_run(&self) -> Result<Option<RunLock>> {
        let lock = match std::fs::File::open(&self.paths.lock) {
            Ok(lock) => lock,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        lock.try_lock()?;
        let lock = RunLock { file: lock, handed_off: false };
        // A competing cleanup can unlink the lock after open and before flock.
        // Never start or recover a different run while holding its old inode.
        let opened = lock.file.metadata()?;
        let current = std::fs::metadata(&self.paths.lock)?;
        if (opened.dev(), opened.ino()) != (current.dev(), current.ino()) {
            bail!("staging lock changed; retry");
        }
        Ok(Some(lock))
    }

    fn session_process_running(state: &RunState) -> Result<bool> {
        if let Some(scope) = &state.process_scope {
            return crate::game::scope_running(scope);
        }
        if let Some(token) = &state.process_token {
            return Ok(crate::game::session_pid(token)?.is_some());
        }
        Ok(state.pid.is_some_and(crate::game::process_group_alive))
    }

    pub(crate) fn stop_scope(&self, scope: &str, before_stop: impl FnOnce()) -> Result<bool> {
        if !crate::game::scope_running(scope)? {
            // If registration has not finished, the launch still owns the
            // lock. Refuse Stop rather than treating a pending scope as gone.
            let _lock = self.lock_run().context("S2MM scope is still starting; retry Stop")?;
            return crate::game::stop_scope(scope, before_stop);
        }
        crate::game::stop_scope(scope, before_stop)
    }

    pub fn session_running(&self, state: &RunState) -> Result<bool> {
        let _lock = match self.lock_run() {
            Ok(lock) => lock,
            Err(error) if matches!(error.downcast_ref(), Some(std::fs::TryLockError::WouldBlock)) => return Ok(true),
            Err(error) => return Err(error),
        };
        Self::session_process_running(state)
    }

    fn ensure_state_stopped(state: &RunState, game_running: bool) -> Result<()> {
        if Self::session_process_running(state)? {
            bail!(tr!(
                "The staging session still has running processes. Wait or use “Stop”.",
                "Процессы staging-сессии ещё работают. Подождите или нажмите «Остановить»."
            ));
        }
        ensure_game_stopped_with(game_running)
    }

    /// Rejects a new run/apply while a staged game or tool is still alive.
    pub fn ensure_run_stopped(&self) -> Result<()> {
        let _lock = self.lock_run()?;
        if let Some(state) = self.load_run_state()? {
            state.ensure_steam_start_finished()?;
            Self::ensure_state_stopped(&state, default_game_running())?;
        } else {
            ensure_game_stopped()?;
        }
        Ok(())
    }

    /// Executes recovery for the current run and clears its state.
    #[cfg(test)]
    pub fn finish_run(&self, game_path: &Path) -> Result<RecoveryOutcome> {
        let _operation = self.lock_operation()?;
        self.finish_run_locked(game_path)
    }

    pub(crate) fn is_watched_run(&self, watched: &std::fs::File) -> Result<bool> {
        // Holding the original file open prevents its inode from being reused.
        let current = match std::fs::metadata(&self.paths.lock) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let watched = watched.metadata()?;
        Ok((watched.dev(), watched.ino()) == (current.dev(), current.ino()))
    }

    pub(crate) fn finish_watched_run_locked(
        &self,
        game_path: &Path,
        watched: &std::fs::File,
    ) -> Result<Option<RecoveryOutcome>> {
        if !self.is_watched_run(watched)? {
            return Ok(None);
        }
        self.finish_run_locked(game_path).map(Some)
    }

    pub(crate) fn finish_run_locked(&self, game_path: &Path) -> Result<RecoveryOutcome> {
        let _lock = self.lock_run()?;
        let Some(state) = self.load_run_state()? else {
            bail!(tr!("No staging run is active", "Нет активного staging-запуска"));
        };
        Self::ensure_state_stopped(&state, default_game_running())?;
        if !state.game_path.is_empty() && !same_path(Path::new(&state.game_path), game_path) {
            bail!(tr!(
                "Staging run belongs to a different game folder: {}",
                "Staging-запуск относится к другой папке игры: {}",
                state.game_path
            ));
        }
        if state.mode == RunMode::Vfs {
            crate::vfs::session::finish(&self.data, &self.overwrite)?;
            self.clear_vfs_state()?;
            return Ok(RecoveryOutcome::default());
        }
        self.recover_state(&state, game_path, |_| Ok(()))
    }

    /// Restores a run left behind by a crash. Safe to call repeatedly.
    #[cfg(test)]
    pub fn recover_pending(&self) -> Result<RecoveryOutcome> {
        self.recover_pending_with(default_game_running)
    }

    /// Testable recovery with an injected "game is running" predicate.
    #[cfg(test)]
    pub fn recover_pending_with(&self, is_game_running: impl Fn() -> bool) -> Result<RecoveryOutcome> {
        let _operation = self.lock_operation()?;
        self.recover_pending_locked_with(is_game_running, |_| Ok(()))
    }

    pub(crate) fn recover_pending_locked(&self) -> Result<RecoveryOutcome> {
        self.recover_pending_locked_with(default_game_running, |_| Ok(()))
    }

    fn recover_pending_locked_with(
        &self,
        is_game_running: impl Fn() -> bool,
        before_restore: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<RecoveryOutcome> {
        let lock = self.lock_run()?;
        let Some(state) = self.load_run_state()? else {
            // A crash between taking the lock and writing run.json leaves only a
            // stale lock. No deployment happened yet, so removing it is safe even
            // while the game is running: there is nothing to recover.
            if lock.is_some() {
                std::fs::remove_file(&self.paths.lock)
                    .with_context(|| tr!("Removing lock {}", "Удаление блокировки {}", self.paths.lock.display()))?;
            }
            return Ok(RecoveryOutcome::default());
        };
        // Only a real pending run needs the game/tool to be stopped. Checking this
        // unconditionally made every startup during a game session report a
        // failed recovery even when there was nothing to recover.
        state.ensure_steam_start_finished()?;
        Self::ensure_state_stopped(&state, is_game_running())?;
        if state.mode == RunMode::Vfs {
            crate::vfs::session::finish(&self.data, &self.overwrite)?;
            self.clear_vfs_state()?;
            return Ok(RecoveryOutcome::default());
        }
        let game_path = PathBuf::from(&state.game_path);
        if !game_path.is_dir() {
            bail!(tr!(
                "Game folder {} from the staging run does not exist",
                "Папка игры {} из staging-запуска не существует",
                game_path.display()
            ));
        }
        self.recover_state(&state, &game_path, before_restore)
    }

    pub fn status(&self) -> Result<StagingStatus> {
        let run = self.load_run_state()?;
        let manifest_files = if self.paths.manifest.exists() { Manifest::load(&self.paths.manifest)?.files.len() } else { 0 };
        let baseline_files = if self.paths.baseline.exists() {
            read_json::<Snapshot>(&self.paths.baseline)?.files.len()
        } else {
            0
        };
        let lock = self.paths.lock.exists();
        Ok(StagingStatus {
            running: run.is_some(),
            stale_lock: lock && run.is_none(),
            run,
            manifest_files,
            baseline_files,
        })
    }

    fn recover_state(
        &self,
        state: &RunState,
        game_path: &Path,
        before_restore: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<RecoveryOutcome> {
        if !self.paths.manifest.exists() {
            bail!(tr!(
                "Staging manifest is missing: {}",
                "Отсутствует staging-манифест: {}",
                self.paths.manifest.display()
            ));
        }
        if !self.paths.baseline.exists() {
            bail!(tr!(
                "Staging baseline is missing: {}",
                "Отсутствует staging-baseline: {}",
                self.paths.baseline.display()
            ));
        }
        let manifest = Manifest::load(&self.paths.manifest)?;
        let baseline: Snapshot = read_json(&self.paths.baseline)?;
        let current = snapshot(game_path, &self.snapshot_options())?;
        before_restore(game_path)?;
        let captured = capture_runtime_configs(&manifest, &current, game_path, &self.overwrite);
        let plan = recovery_plan_with_known_baseline(&manifest, &baseline, &current);
        let mut outcome = execute_plan(&plan, game_path, &self.overwrite)?;
        outcome.game_path = game_path.to_string_lossy().into_owned();
        outcome.captured = captured;
        outcome.removed_dirs = cleanup_empty_dirs(game_path, &state.created_dirs, &manifest);
        self.clear_run_state()?;
        Ok(outcome)
    }

    fn load_run_state(&self) -> Result<Option<RunState>> {
        if !self.paths.run.exists() {
            return Ok(None);
        }
        let state: RunState = read_json(&self.paths.run)?;
        Ok(Some(state))
    }

    fn snapshot_options(&self) -> SnapshotOptions {
        SnapshotOptions::for_s2mm(&self.data, &self.paths.root, &self.overwrite)
    }

    fn clear_run_state(&self) -> Result<()> {
        // run.json first: once it is gone the run is considered finished even if a
        // later cleanup step fails. The lock is removed last.
        let mut first_error = None;
        for path in [&self.paths.run, &self.paths.manifest, &self.paths.baseline, &self.paths.lock] {
            if path.exists() {
                if let Err(error) = std::fs::remove_file(path) {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        match first_error {
            Some(error) => Err(error).with_context(|| tr!("Cleaning up staging state", "Очистка staging-состояния")),
            None => Ok(()),
        }
    }
}

fn default_game_running() -> bool {
    !cfg!(test) && crate::game::is_running()
}

fn ensure_game_stopped() -> Result<()> {
    ensure_game_stopped_with(default_game_running())
}

fn ensure_game_stopped_with(running: bool) -> Result<()> {
    if running {
        bail!(tr!(
            "Stalker 2 is running. Please close the game and try again.",
            "Stalker 2 запущен. Закройте игру и попробуйте снова."
        ));
    }
    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// Folders that will be created by this deployment and can be cleaned up when
/// they are empty afterwards. Existing folders are never candidates.
fn created_dirs(game_path: &Path, plan: &Plan, deployment: &Deployment) -> Vec<String> {
    let mut dirs = BTreeSet::new();
    for dir in &deployment.dirs {
        dirs.insert(dir.target.clone());
    }
    for dir in &plan.dirs {
        let exists = safe_game_path(game_path, &dir.target).map(|path| path.is_dir()).unwrap_or(false);
        if !exists {
            dirs.insert(dir.target.clone());
        }
    }
    for file in &plan.files {
        let mut parent = Path::new(&file.target).parent();
        while let Some(path) = parent {
            if path.as_os_str().is_empty() {
                break;
            }
            let rel = path.to_string_lossy().replace('\\', "/");
            if !safe_game_path(game_path, &rel).map(|path| path.is_dir()).unwrap_or(false) {
                dirs.insert(rel);
            }
            parent = path.parent();
        }
    }
    dirs.into_iter().collect()
}

/// Persists runtime changes to mod-owned configs back into the mod library
/// (MO2 behaviour) and keeps non-mod runtime files in Overwrite. Recovery then
/// removes/restores the deployed game files.
fn capture_runtime_configs(manifest: &Manifest, current: &Snapshot, game_path: &Path, overwrite: &Path) -> usize {
    let current_by_key: BTreeMap<String, &SnapshotEntry> =
        current.files.iter().map(|entry| (entry.path.to_lowercase(), entry)).collect();
    let mut captured = 0;
    for file in &manifest.files {
        let Some(now) = current_by_key.get(&file.target.to_lowercase()) else { continue };
        if now.size == file.size && now.mtime == file.mtime {
            continue;
        }
        let ext = crate::util::ext_lower(&file.target);
        if ext == "log" {
            continue;
        }
        let Ok(current_path) = safe_game_path(game_path, &now.path) else { continue };

        let mut saved_to_mod = false;
        if file.mod_id != OVERWRITE_MOD_ID {
            if !crate::util::CONFIG_EXTS.contains(&ext.as_str()) {
                continue;
            }
            if let Some(source) = file.source.as_deref() {
                let source = Path::new(source);
                if !source.starts_with(game_path) {
                    match crate::util::copy_atomic(&current_path, source) {
                        Ok(()) => {
                            captured += 1;
                            saved_to_mod = true;
                        }
                        Err(error) => eprintln!(
                            "staging: could not write config {} back to the mod library: {error:#}",
                            file.target
                        ),
                    }
                }
            }
        }

        if !saved_to_mod {
            let destination = crate::util::join_rel(overwrite, &file.target);
            match copy_with_retry(&current_path, &destination) {
                Ok(()) => captured += 1,
                Err(error) => eprintln!("staging: could not capture {} to Overwrite: {error}", file.target),
            }
        }
    }
    captured
}

fn copy_with_retry(source: &Path, destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut last = None;
    for attempt in 0..3 {
        match std::fs::copy(source, destination) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last = Some(error);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("copy failed")))
}

fn execute_plan(plan: &RecoveryPlan, game_path: &Path, overwrite: &Path) -> Result<RecoveryOutcome> {
    let mut outcome = RecoveryOutcome { game_path: plan.game_path.clone(), actions: plan.actions.len(), ..RecoveryOutcome::default() };
    for action in &plan.actions {
        match action {
            RecoveryAction::Restore { target, backup, .. } => restore_file(game_path, target, backup, &mut outcome)?,
            RecoveryAction::Remove { target, .. } => remove_file(game_path, target, &mut outcome)?,
            RecoveryAction::MoveToOverwrite { target } => move_to_overwrite(game_path, overwrite, target, &mut outcome)?,
            RecoveryAction::LeaveAlone { .. } => outcome.left_alone += 1,
        }
    }
    Ok(outcome)
}

fn restore_file(game_path: &Path, target: &str, backup: &str, outcome: &mut RecoveryOutcome) -> Result<()> {
    let path = safe_game_path(game_path, target)?;
    let backup = PathBuf::from(backup);
    // A missing backup means an earlier attempt already restored it. Never delete
    // the current file in that case.
    if !backup.exists() {
        outcome.left_alone += 1;
        return Ok(());
    }
    if path.exists() {
        if path.is_dir() {
            bail!(tr!(
                "Target is a folder, not a deployment file: {}",
                "Цель является папкой, а не файлом развёртывания: {}",
                path.display()
            ));
        }
        std::fs::remove_file(&path).with_context(|| tr!("Removing {}", "Удаление {}", target))?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    move_path(&backup, &path)
        .with_context(|| tr!("Restoring original {}", "Восстановление оригинала {}", target))?;
    outcome.restored += 1;
    Ok(())
}

fn remove_file(game_path: &Path, target: &str, outcome: &mut RecoveryOutcome) -> Result<()> {
    let path = safe_game_path(game_path, target)?;
    if path.exists() {
        if path.is_dir() {
            bail!(tr!(
                "Target is a folder, not a deployment file: {}",
                "Цель является папкой, а не файлом развёртывания: {}",
                path.display()
            ));
        }
        std::fs::remove_file(&path).with_context(|| tr!("Removing {}", "Удаление {}", target))?;
        outcome.removed += 1;
    } else {
        outcome.left_alone += 1;
    }
    Ok(())
}

fn move_to_overwrite(game_path: &Path, overwrite: &Path, target: &str, outcome: &mut RecoveryOutcome) -> Result<()> {
    let source = safe_game_path(game_path, target)?;
    if !source.exists() {
        outcome.left_alone += 1;
        return Ok(());
    }
    if source.is_dir() {
        bail!(tr!(
            "Only files can be moved to Overwrite: {}",
            "В Overwrite можно перемещать только файлы: {}",
            target
        ));
    }
    let (destination, renamed) = unique_overwrite_path(overwrite, target)?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    move_path(&source, &destination)
        .with_context(|| tr!("Moving {} to Overwrite", "Перемещение {} в Overwrite", target))?;
    outcome.moved_to_overwrite += 1;
    outcome.overwrite.push(OverwriteMove {
        source: target.to_string(),
        target: rel_path(overwrite, &destination),
        renamed,
    });
    Ok(())
}

fn unique_overwrite_path(overwrite: &Path, target: &str) -> Result<(PathBuf, bool)> {
    let rel = normalize_relative(target)?;
    let base = join_rel(overwrite, &rel);
    if !base.exists() {
        return Ok((base, false));
    }
    let rel_path = Path::new(&rel);
    let parent = rel_path.parent().filter(|path| !path.as_os_str().is_empty());
    let stem = rel_path.file_stem().map(|value| value.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let extension = rel_path.extension().map(|value| value.to_string_lossy().into_owned());
    for suffix in 1..=10_000u32 {
        let name = match &extension {
            Some(extension) => format!("{stem}.{suffix}.{extension}"),
            None => format!("{stem}.{suffix}"),
        };
        let candidate_rel = match parent {
            Some(parent) => format!("{}/{name}", parent.to_string_lossy().replace('\\', "/")),
            None => name,
        };
        let candidate = join_rel(overwrite, &candidate_rel);
        if !candidate.exists() {
            return Ok((candidate, true));
        }
    }
    bail!(tr!(
        "No free Overwrite name for {}",
        "Нет свободного имени Overwrite для {}",
        target
    ))
}

fn cleanup_empty_dirs(game_path: &Path, created: &[String], manifest: &Manifest) -> usize {
    let mut candidates: BTreeSet<String> = created.iter().cloned().collect();
    for file in &manifest.files {
        let mut parent = Path::new(&file.target).parent();
        while let Some(path) = parent {
            if path.as_os_str().is_empty() {
                break;
            }
            candidates.insert(path.to_string_lossy().replace('\\', "/"));
            parent = path.parent();
        }
    }
    for root in CLEANUP_ROOTS {
        let path = join_rel(game_path, root);
        if !path.is_dir() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&path).min_depth(1).into_iter().flatten() {
            if entry.file_type().is_dir() {
                candidates.insert(rel_path(game_path, entry.path()));
            }
        }
    }

    let protected: BTreeSet<String> = PROTECTED_DIRS.iter().map(|dir| dir.to_lowercase()).collect();
    let mut sorted: Vec<String> = candidates.into_iter().collect();
    sorted.sort_by_key(|dir| std::cmp::Reverse(dir.matches('/').count()));
    let mut removed = 0;
    for rel in sorted {
        if protected.contains(&rel.to_lowercase()) {
            continue;
        }
        let Ok(path) = safe_game_path(game_path, &rel) else { continue };
        if path.is_dir() && std::fs::remove_dir(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn normalize_relative(value: &str) -> Result<String> {
    let value = value.replace('\\', "/");
    if value.is_empty() || value.starts_with('/') || value.contains(':') {
        bail!(tr!("Invalid game path: {}", "Недопустимый путь игры: {}", value));
    }
    let mut parts = Vec::new();
    for part in value.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            bail!(tr!("Invalid game path: {}", "Недопустимый путь игры: {}", value));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        bail!(tr!("Invalid game path: {}", "Недопустимый путь игры: {}", value));
    }
    Ok(parts.join("/"))
}

fn safe_game_path(game_path: &Path, target: &str) -> Result<PathBuf> {
    Ok(join_rel(game_path, &normalize_relative(target)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TargetKind;
    use crate::model::DeployedFile;
    use crate::plan::PlannedFile;
    use crate::staging::manifest::ManifestEntry;

    struct Fixture {
        root: PathBuf,
        data: PathBuf,
        overwrite: PathBuf,
        game: PathBuf,
        staging: Staging,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fixture(tag: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("s2mm-staging-state-{tag}-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let overwrite = data.join("overwrite");
        let game = root.join("game");
        std::fs::create_dir_all(game.join("Stalker2/Content/Paks/~mods")).unwrap();
        std::fs::create_dir_all(&overwrite).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let staging = Staging::new(&data, &overwrite);
        Fixture { root, data, overwrite, game, staging }
    }

    fn write(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = join_rel(root, rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn plan(target: &str, src: &Path) -> Plan {
        let (size, mtime) = crate::util::file_meta(src);
        Plan {
            files: vec![PlannedFile {
                mod_id: "mod".into(),
                src: src.to_path_buf(),
                logical: "file".into(),
                target: target.into(),
                kind: TargetKind::Pak,
                size,
                mtime,
            }],
            fingerprint: "fp".into(),
            ..Plan::default()
        }
    }

    fn empty_plan() -> Plan {
        Plan { fingerprint: "empty".into(), ..Plan::default() }
    }

    #[test]
    fn begin_finish_happy_path_removes_deployed_file() {
        let f = fixture("happy");
        let baseline_file = write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");
        let src = write(&f.root, "mods/m/files/mod.pak", b"moddata");
        let plan = plan("Stalker2/Content/Paks/~mods/mod.pak", &src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };

        let started = f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        assert_eq!(started.state.baseline_files, 1);
        assert!(f.staging.paths.run.exists());
        assert!(f.staging.paths.baseline.exists());
        assert!(f.staging.paths.manifest.exists());
        assert!(f.staging.paths.lock.exists());

        // Simulate the deployment itself (phase 3 will do this).
        write(&f.game, "Stalker2/Content/Paks/~mods/mod.pak", b"moddata");
        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.removed, 1);
        assert_eq!(std::fs::read(&baseline_file).unwrap(), b"game");
        assert!(!f.game.join("Stalker2/Content/Paks/~mods/mod.pak").exists());
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.baseline.exists());
        assert!(!f.staging.paths.manifest.exists());
        assert!(!f.staging.paths.lock.exists());
    }

    #[test]
    fn begin_refuses_second_run_with_typed_error() {
        let f = fixture("double");
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap();
        let error = f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap_err();
        assert!(matches!(error, BeginRunError::AlreadyRunning { .. }), "unexpected error: {error:?}");
        f.staging.finish_run(&f.game).unwrap();
    }

    #[test]
    fn crash_between_begin_and_finish_recovers_and_is_idempotent() {
        let f = fixture("crash");
        let src = write(&f.root, "mods/m/files/mod.pak", b"moddata");
        let plan = plan("Stalker2/Content/Paks/~mods/mod.pak", &src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        write(&f.game, "Stalker2/Content/Paks/~mods/mod.pak", b"moddata");

        let first = f.staging.recover_pending().unwrap();
        assert_eq!(first.removed, 1);
        assert!(!f.game.join("Stalker2/Content/Paks/~mods/mod.pak").exists());
        assert!(!f.staging.paths.lock.exists());

        let second = f.staging.recover_pending().unwrap();
        assert_eq!(second.actions, 0);
        assert_eq!(second.removed, 0);
        assert_eq!(second.restored, 0);
    }

    #[test]
    fn stale_lock_is_removed_without_touching_the_game() {
        let f = fixture("lock");
        write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");
        write(&f.data, "staging/lock", b"stale");
        assert!(f.staging.status().unwrap().stale_lock);
        let outcome = f.staging.recover_pending().unwrap();
        assert_eq!(outcome.actions, 0);
        assert!(!f.staging.paths.lock.exists());
        assert_eq!(std::fs::read(f.game.join("Stalker2/Content/Paks/game.pak")).unwrap(), b"game");
    }

    #[test]
    fn no_pending_run_does_not_fail_when_game_is_running() {
        let f = fixture("no-pending-running");
        write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");

        // Starting S2MM while the game is already running must not report a
        // failed recovery when there is no staging run to recover.
        let outcome = f.staging.recover_pending_with(|| true).unwrap();
        assert_eq!(outcome.actions, 0);
        assert!(!f.staging.paths.lock.exists());
        assert_eq!(std::fs::read(f.game.join("Stalker2/Content/Paks/game.pak")).unwrap(), b"game");
    }

    #[test]
    fn pending_run_refuses_recovery_while_game_is_running() {
        let f = fixture("pending-running");
        let src = write(&f.root, "mods/m/files/mod.pak", b"moddata");
        let plan = plan("Stalker2/Content/Paks/~mods/mod.pak", &src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        write(&f.game, "Stalker2/Content/Paks/~mods/mod.pak", b"moddata");

        let error = f.staging.recover_pending_with(|| true).unwrap_err();
        assert!(error.to_string().contains("Stalker 2"), "unexpected error: {error:#}");
        assert!(f.staging.paths.run.exists());
        assert!(f.staging.paths.lock.exists());
        assert!(f.staging.paths.manifest.exists());
        assert!(f.game.join("Stalker2/Content/Paks/~mods/mod.pak").exists());
    }

    #[test]
    fn stale_lock_is_removed_even_when_game_is_running() {
        let f = fixture("stale-lock-running");
        write(&f.data, "staging/lock", b"stale");
        let outcome = f.staging.recover_pending_with(|| true).unwrap();
        assert_eq!(outcome.actions, 0);
        assert!(!f.staging.paths.lock.exists());
    }

    #[test]
    fn user_files_are_preserved_in_overwrite_and_unchanged_files_stay() {
        let f = fixture("users");
        write(&f.game, "Stalker2/Config/user.ini", b"save");
        write(&f.game, "Stalker2/Config/keep.ini", b"keep");
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap();

        write(&f.game, "Stalker2/Config/user.ini", b"save-updated");
        write(&f.game, "Stalker2/Config/new.ini", b"new-save");
        let outcome = f.staging.finish_run(&f.game).unwrap();

        assert_eq!(outcome.removed, 0);
        assert_eq!(outcome.moved_to_overwrite, 2);
        assert_eq!(std::fs::read(f.overwrite.join("Stalker2/Config/user.ini")).unwrap(), b"save-updated");
        assert_eq!(std::fs::read(f.overwrite.join("Stalker2/Config/new.ini")).unwrap(), b"new-save");
        assert!(!f.game.join("Stalker2/Config/user.ini").exists());
        assert!(!f.game.join("Stalker2/Config/new.ini").exists());
        assert_eq!(std::fs::read(f.game.join("Stalker2/Config/keep.ini")).unwrap(), b"keep");
    }

    #[test]
    fn overwrite_move_preserves_paths_and_never_overwrites() {
        let f = fixture("overwrite");
        write(&f.overwrite, "Stalker2/Config/new/config.ini", b"existing");
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap();
        write(&f.game, "Stalker2/Config/new/config.ini", b"captured");

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.moved_to_overwrite, 1);
        assert!(outcome.overwrite[0].renamed);
        assert_eq!(outcome.overwrite[0].target, "Stalker2/Config/new/config.1.ini");
        assert_eq!(std::fs::read(f.overwrite.join("Stalker2/Config/new/config.ini")).unwrap(), b"existing");
        assert_eq!(std::fs::read(f.overwrite.join("Stalker2/Config/new/config.1.ini")).unwrap(), b"captured");
    }

    #[test]
    fn restore_moves_backup_content_back() {
        let f = fixture("restore");
        let target = "Stalker2/Config/engine.ini";
        write(&f.game, target, b"vanilla");
        let src = write(&f.root, "mods/m/files/engine.ini", b"modded");
        let backup = write(&f.data, "backups/Stalker2/Config/engine.ini", b"vanilla");
        let plan = plan(target, &src);
        let deployment = Deployment {
            game_path: f.game.to_string_lossy().into_owned(),
            files: vec![DeployedFile {
                target: target.into(),
                source: src.to_string_lossy().into_owned(),
                mod_id: "mod".into(),
                size: 7,
                mtime: 1,
                backup: Some(backup.to_string_lossy().into_owned()),
            }],
            ..Deployment::default()
        };
        f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        // deploy: original moved to backup, mod file placed at the target
        std::fs::remove_file(f.game.join(target)).unwrap();
        write(&f.game, target, b"modded");

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.restored, 1);
        assert_eq!(std::fs::read(f.game.join(target)).unwrap(), b"vanilla");
        assert!(!backup.exists());
    }

    #[test]
    fn created_empty_directories_are_removed() {
        let f = fixture("dirs");
        let src = write(&f.root, "mods/m/files/mod.pak", b"moddata");
        let plan = plan("Stalker2/Content/Paks/~mods/newdir/mod.pak", &src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        let created = f.game.join("Stalker2/Content/Paks/~mods/newdir");
        write(&f.game, "Stalker2/Content/Paks/~mods/newdir/mod.pak", b"moddata");
        assert!(created.is_dir());

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.removed, 1);
        assert_eq!(outcome.removed_dirs, 1);
        assert!(!created.exists());
        assert!(f.game.join("Stalker2/Content/Paks/~mods").is_dir());
    }

    #[test]
    fn record_deployment_adds_backups_created_by_apply() {
        let f = fixture("record");
        let target = "Stalker2/Config/engine.ini";
        write(&f.game, target, b"vanilla");
        let src = write(&f.root, "mods/m/files/engine.ini", b"modded");
        let plan = plan(target, &src);
        // begin sees only the previous (empty) deployment
        f.staging.begin_run(&f.game, &plan, &Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() })
            .unwrap();
        // deploy::apply moves the original to backup and places the mod file
        let backup = write(&f.data, "backups/Stalker2/Config/engine.ini", b"vanilla");
        std::fs::remove_file(f.game.join(target)).unwrap();
        write(&f.game, target, b"modded");
        let applied = Deployment {
            game_path: f.game.to_string_lossy().into_owned(),
            files: vec![DeployedFile {
                target: target.into(),
                source: src.to_string_lossy().into_owned(),
                mod_id: "mod".into(),
                size: 6,
                mtime: 1,
                backup: Some(backup.to_string_lossy().into_owned()),
            }],
            ..Deployment::default()
        };
        f.staging.record_deployment(&f.game, &plan, &applied).unwrap();

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.restored, 1);
        assert_eq!(std::fs::read(f.game.join(target)).unwrap(), b"vanilla");
        assert!(!backup.exists());
    }

    #[test]
    fn ignored_runtime_files_stay_in_game_while_paks_and_dlls_are_captured() {
        let f = fixture("ignore-runtime");
        write(&f.game, "Stalker2/Saved/user.sav", b"before");
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap();

        write(&f.game, "Stalker2/Saved/user.sav", b"after");
        write(&f.game, "Stalker2/Saved/new.sav", b"new");
        write(&f.game, "Stalker2/Logs/game.log", b"log");
        write(&f.game, "Stalker2/Crashes/crash.dmp", b"dump");
        write(&f.game, "foo.log", b"log");
        write(&f.game, "bar.dmp", b"dump");
        write(&f.game, "Stalker2/Content/Paks/~mods/tool.pak", b"pak");
        write(&f.game, "Stalker2/Binaries/Win64/tool.dll", b"dll");

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.moved_to_overwrite, 2);
        assert!(f.overwrite.join("Stalker2/Content/Paks/~mods/tool.pak").is_file());
        assert!(f.overwrite.join("Stalker2/Binaries/Win64/tool.dll").is_file());
        assert!(!f.overwrite.join("Stalker2/Saved").exists());
        assert!(!f.overwrite.join("Stalker2/Logs").exists());
        assert!(!f.overwrite.join("foo.log").exists());
        assert!(!f.overwrite.join("bar.dmp").exists());

        assert_eq!(std::fs::read(f.game.join("Stalker2/Saved/user.sav")).unwrap(), b"after");
        assert!(f.game.join("Stalker2/Saved/new.sav").is_file());
        assert!(f.game.join("Stalker2/Logs/game.log").is_file());
        assert!(f.game.join("Stalker2/Crashes/crash.dmp").is_file());
        assert!(f.game.join("foo.log").is_file());
        assert!(f.game.join("bar.dmp").is_file());
    }

    #[test]
    fn cleanup_removes_empty_mod_dirs_but_not_protected_roots() {
        let f = fixture("cleanup-roots");
        let wrapper = f.game.join("Stalker2/Content/Paks/~mods/Wrapper/Sub");
        let feature = f.game.join("Stalker2/Mods/Feature/Content/Paks/Windows");
        let lua = f.game.join("Stalker2/Binaries/Win64/ue4ss/Mods/Lua/Sub");
        let kept = f.game.join("Stalker2/Content/Paks/~mods/Kept");
        std::fs::create_dir_all(&wrapper).unwrap();
        std::fs::create_dir_all(&feature).unwrap();
        std::fs::create_dir_all(&lua).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("user.txt"), b"keep").unwrap();

        let entry = |target: &str| ManifestEntry {
            target: target.into(),
            mod_id: "m".into(),
            source: None,
            size: 0,
            mtime: 0,
            hash: None,
            backup: None,
        };
        let manifest = Manifest {
            files: vec![
                entry("Stalker2/Content/Paks/~mods/Wrapper/Sub/a.pak"),
                entry("Stalker2/Mods/Feature/Content/Paks/Windows/b.pak"),
                entry("Stalker2/Binaries/Win64/ue4ss/Mods/Lua/Sub/c.pak"),
                entry("Stalker2/Content/Paks/~mods/Kept/Keep.pak"),
            ],
            ..Manifest::default()
        };
        let removed = cleanup_empty_dirs(&f.game, &[], &manifest);
        assert!(removed > 0);
        assert!(!f.game.join("Stalker2/Content/Paks/~mods/Wrapper").exists());
        assert!(!f.game.join("Stalker2/Mods/Feature").exists());
        assert!(!f.game.join("Stalker2/Binaries/Win64/ue4ss/Mods/Lua").exists());
        assert!(f.game.join("Stalker2/Content/Paks/~mods").is_dir());
        assert!(f.game.join("Stalker2/Mods").is_dir());
        assert!(f.game.join("Stalker2/Binaries/Win64/ue4ss/Mods").is_dir());
        assert!(kept.join("user.txt").is_file());
    }

    #[test]
    fn finish_captures_modified_mod_config_before_removing_it() {
        let f = fixture("capture-config");
        let src = write(&f.root, "mods/m/files/S2AE.cfg", b"mod");
        let plan = plan("Stalker2/Config/S2AE.cfg", &src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &plan, &deployment).unwrap();
        write(&f.game, "Stalker2/Config/S2AE.cfg", b"changed");

        let outcome = f.staging.finish_run(&f.game).unwrap();
        assert_eq!(outcome.captured, 1);
        assert_eq!(std::fs::read(&src).unwrap(), b"changed");
        assert!(!f.overwrite.join("Stalker2/Config/S2AE.cfg").exists());
        assert!(!f.game.join("Stalker2/Config/S2AE.cfg").exists());
    }

    #[test]
    fn captures_only_changed_configs_and_overwrite_owned_files() {
        let f = fixture("capture-rules");
        let config = "Stalker2/Config/unchanged.cfg";
        let log = "Stalker2/Logs/run.log";
        let preset = "Stalker2/Config/presets/view.s2preset";
        write(&f.game, config, b"same");
        write(&f.game, log, b"changed-log");
        write(&f.game, preset, b"new");
        let manifest = Manifest {
            files: vec![
                ManifestEntry { target: config.into(), mod_id: "m".into(), source: None, size: 4, mtime: 10, hash: None, backup: None },
                ManifestEntry { target: log.into(), mod_id: "m".into(), source: None, size: 4, mtime: 10, hash: None, backup: None },
                ManifestEntry { target: preset.into(), mod_id: OVERWRITE_MOD_ID.into(), source: None, size: 1, mtime: 1, hash: None, backup: None },
            ],
            ..Manifest::default()
        };
        let current = Snapshot {
            root: f.game.to_string_lossy().into_owned(),
            taken_at: 1,
            files: vec![
                SnapshotEntry { path: config.into(), size: 4, mtime: 10 },
                SnapshotEntry { path: log.into(), size: 11, mtime: 11 },
                SnapshotEntry { path: preset.into(), size: 3, mtime: 12 },
            ],
        };
        let captured = capture_runtime_configs(&manifest, &current, &f.game, &f.overwrite);
        assert_eq!(captured, 1);
        assert!(!f.overwrite.join(config).exists());
        assert!(!f.overwrite.join(log).exists());
        assert_eq!(std::fs::read(f.overwrite.join(preset)).unwrap(), b"new");
    }

    #[test]
    fn writes_ue4ss_framework_configs_back_to_mod_library() {
        let f = fixture("capture-framework");
        let settings = "Stalker2/Binaries/Win64/ue4ss/UE4SS-settings.ini";
        let vtable = "Stalker2/Binaries/Win64/ue4ss/VTableLayout.ini";
        let mods_txt = "Stalker2/Binaries/Win64/ue4ss/Mods/mods.txt";
        let sources = [
            write(&f.root, "mods/m/files/UE4SS-settings.ini", b"old"),
            write(&f.root, "mods/m/files/VTableLayout.ini", b"old"),
            write(&f.root, "mods/m/files/mods.txt", b"old"),
        ];
        for target in [settings, vtable, mods_txt] {
            write(&f.game, target, b"changed");
        }
        let entry = |target: &str, source: &Path| ManifestEntry {
            target: target.into(),
            mod_id: "m".into(),
            source: Some(source.to_string_lossy().into_owned()),
            size: 1,
            mtime: 1,
            hash: None,
            backup: None,
        };
        let manifest = Manifest {
            files: vec![
                entry(settings, &sources[0]),
                entry(vtable, &sources[1]),
                entry(mods_txt, &sources[2]),
            ],
            ..Manifest::default()
        };
        let current = Snapshot {
            root: f.game.to_string_lossy().into_owned(),
            taken_at: 2,
            files: [settings, vtable, mods_txt]
                .iter()
                .map(|path| SnapshotEntry { path: (*path).into(), size: 7, mtime: 2 })
                .collect(),
        };
        let captured = capture_runtime_configs(&manifest, &current, &f.game, &f.overwrite);
        assert_eq!(captured, 3);
        for source in &sources {
            assert_eq!(std::fs::read(source).unwrap(), b"changed");
        }
        assert!(!f.overwrite.join(settings).exists());
        assert!(!f.overwrite.join(vtable).exists());
        assert!(!f.overwrite.join(mods_txt).exists());
    }

    #[test]
    fn apply_recovers_active_run_then_starts_fresh_baseline() {
        let f = fixture("recover-apply");
        write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");
        let first_src = write(&f.root, "mods/m/files/first.pak", b"first");
        let first_plan = plan("Stalker2/Content/Paks/~mods/first.pak", &first_src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &first_plan, &deployment).unwrap();
        write(&f.game, "Stalker2/Content/Paks/~mods/first.pak", b"first");

        let second_src = write(&f.root, "mods/m/files/second.pak", b"second");
        let second_plan = plan("Stalker2/Content/Paks/~mods/second.pak", &second_src);
        let operation = f.staging.lock_operation().unwrap();
        assert!(f.staging.prepare_apply_locked_with(|| false, |_| Ok(())).unwrap());
        let started = f.staging.begin_run(&f.game, &second_plan, &deployment).unwrap();
        drop(operation);

        assert!(!f.game.join("Stalker2/Content/Paks/~mods/first.pak").exists());
        assert!(f.game.join("Stalker2/Content/Paks/game.pak").exists());
        assert_eq!(started.state.baseline_files, 1);
        let baseline: Snapshot = read_json(&f.staging.paths.baseline).unwrap();
        assert!(baseline.files.iter().all(|entry| !entry.path.ends_with("first.pak")));
        let manifest = Manifest::load(&f.staging.paths.manifest).unwrap();
        assert!(manifest.find("Stalker2/Content/Paks/~mods/second.pak").is_some());
        assert!(manifest.find("Stalker2/Content/Paks/~mods/first.pak").is_none());
        assert!(f.staging.paths.run.exists());
        f.staging.finish_run(&f.game).unwrap();
    }

    #[test]
    fn apply_refuses_active_run_when_game_is_running() {
        let f = fixture("recover-running");
        let first_src = write(&f.root, "mods/m/files/first.pak", b"first");
        let first_plan = plan("Stalker2/Content/Paks/~mods/first.pak", &first_src);
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &first_plan, &deployment).unwrap();
        let deployed = write(&f.game, "Stalker2/Content/Paks/~mods/first.pak", b"first");
        let run_before = std::fs::read(&f.staging.paths.run).unwrap();

        let _operation = f.staging.lock_operation().unwrap();
        let result = f.staging.prepare_apply_locked_with(|| true, |_| panic!("capture ran before liveness check"));
        assert!(result.is_err());

        assert_eq!(std::fs::read(&f.staging.paths.run).unwrap(), run_before);
        assert_eq!(std::fs::read(&deployed).unwrap(), b"first");
        assert!(f.staging.paths.lock.exists());
        let manifest = Manifest::load(&f.staging.paths.manifest).unwrap();
        assert!(manifest.find("Stalker2/Content/Paks/~mods/first.pak").is_some());
        assert!(manifest.find("Stalker2/Content/Paks/~mods/second.pak").is_none());
    }

    #[test]
    fn classifies_external_game_versus_owned_runs() {
        assert!(matches!(classify_run(None, false, false), RunView::None));
        assert!(matches!(classify_run(None, true, false), RunView::External { .. }));

        let mut state = RunState::default();
        state.kind = RunKind::Game;
        state.started_at = 10;
        match classify_run(Some(&state), true, false) {
            RunView::Owned { label, started_at, owned, run_kind, alive, .. } => {
                assert_eq!(label, "Stalker 2");
                assert_eq!(started_at, 10);
                assert!(owned);
                assert_eq!(run_kind, RunKind::Game);
                assert!(alive);
            }
            other => panic!("unexpected run view: {other:?}"),
        }

        state.kind = RunKind::Tool;
        state.tool_id = Some("tool-1".into());
        state.tool_name = Some("Packer".into());
        state.pid = Some(42);
        state.process_started_at = 20;
        match classify_run(Some(&state), false, true) {
            RunView::Owned { label, started_at, run_kind, tool_id, pid, alive, .. } => {
                assert_eq!(label, "Packer");
                assert_eq!(started_at, 20);
                assert_eq!(run_kind, RunKind::Tool);
                assert_eq!(tool_id.as_deref(), Some("tool-1"));
                assert_eq!(pid, Some(42));
                assert!(alive);
            }
            other => panic!("unexpected run view: {other:?}"),
        }
        let value = serde_json::to_value(classify_run(Some(&state), false, true)).unwrap();
        assert_eq!(value["kind"], "owned");
        assert!(value.get("startedAt").is_some());
        assert!(value.get("runKind").is_some());
        assert!(value.get("toolId").is_some());
    }

    #[test]
    fn ensure_run_stopped_detects_an_alive_tool_group() {
        use std::os::unix::process::CommandExt;
        let f = fixture("tool-stop");
        let deployment = Deployment { game_path: f.game.to_string_lossy().into_owned(), ..Deployment::default() };
        f.staging.begin_run(&f.game, &empty_plan(), &deployment).unwrap();
        let mut child = std::process::Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        f.staging.record_session(RunKind::Tool, Some("tool".into()), Some("Sleep".into()), Some(child.id())).unwrap();

        assert!(f.staging.ensure_run_stopped().is_err());
        crate::game::stop_process_tree(child.id(), true).unwrap();
        let _ = child.wait();
        assert!(f.staging.ensure_run_stopped().is_ok());
        f.staging.finish_run(&f.game).unwrap();
    }

    #[test]
    fn a_starting_proton_group_owns_staging_before_the_game_process_exists() {
        use std::os::unix::process::CommandExt;
        let f = fixture("proton-start");
        f.staging.begin_vfs(&f.game).unwrap();
        let mut child = std::process::Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        f.staging.record_session(RunKind::Game, None, None, Some(child.id())).unwrap();
        let state = f.staging.load_run_state().unwrap().unwrap();
        let view = classify_run(Some(&state), false, true);
        let busy = f.staging.ensure_run_stopped();
        crate::game::stop_process_tree(child.id(), true).unwrap();
        child.wait().unwrap();
        f.staging.finish_run(&f.game).unwrap();

        assert!(busy.is_err());
        assert!(matches!(view, RunView::Owned { alive: true, run_kind: RunKind::Game, .. }));
    }

    #[test]
    fn recovery_waits_for_the_launch_lock_before_any_pid_is_recorded() {
        let f = fixture("spawn-window");
        f.staging.begin_vfs(&f.game).unwrap();
        let lock = std::fs::File::open(&f.staging.paths.lock).unwrap();
        lock.try_lock().unwrap();

        assert!(f.staging.recover_pending_with(|| false).is_err());
        assert!(f.staging.paths.run.exists());
        drop(lock);
        f.staging.recover_pending_with(|| false).unwrap();
    }

    #[test]
    fn a_late_watcher_cannot_finish_the_replacement_run_in_the_same_game_folder() {
        let f = fixture("late-watcher");
        f.staging.begin_vfs(&f.game).unwrap();
        let watched = std::fs::File::open(&f.staging.paths.lock).unwrap();
        f.staging.recover_pending_with(|| false).unwrap();
        f.staging.begin_vfs(&f.game).unwrap();

        assert!(f.staging.finish_watched_run_locked(&f.game, &watched).unwrap().is_none());
        assert!(f.staging.paths.run.exists());
    }

    #[test]
    fn recovery_releases_the_run_lock_even_if_a_concurrent_fork_inherited_it() {
        let f = fixture("inherited-recovery-lock");
        f.staging.begin_vfs(&f.game).unwrap();
        let inherited = std::cell::OnceCell::new();
        let _ = f.staging.recover_pending_with(|| {
            for entry in std::fs::read_dir("/proc/self/fd").unwrap().flatten() {
                if std::fs::read_link(entry.path()).ok().as_ref() == Some(&f.staging.paths.lock) {
                    let fd: libc::c_int = entry.file_name().to_str().unwrap().parse().unwrap();
                    let duplicate = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
                    assert!(duplicate >= 0);
                    use std::os::fd::FromRawFd;
                    inherited.set(unsafe { std::fs::File::from_raw_fd(duplicate) }).unwrap();
                    return true;
                }
            }
            panic!("recovery did not hold the run lock");
        });
        assert!(inherited.get().is_some());
        f.staging.recover_pending_with(|| false).unwrap();
    }

    #[test]
    fn a_recent_steam_dispatch_is_unowned_and_keeps_staging_during_startup() {
        let f = fixture("steam-dispatch");
        f.staging.begin_vfs(&f.game).unwrap();
        f.staging.record_session(RunKind::Game, None, None, None).unwrap();
        let state = f.staging.load_run_state().unwrap().unwrap();

        assert!(matches!(classify_run(Some(&state), false, false), RunView::External { .. }));
        assert!(f.staging.recover_pending_with(|| false).is_err());
        assert!(f.staging.paths.run.exists());
        f.staging.finish_run(&f.game).unwrap();
    }

    #[test]
    fn an_invalid_scope_record_cannot_stop_a_foreign_unit_or_recover_staging() {
        let f = fixture("invalid-scope");
        f.staging.begin_vfs(&f.game).unwrap();
        let mut state = f.staging.load_run_state().unwrap().unwrap();
        let foreign = "graphical-session.target";
        state.process_scope = Some(foreign.to_string());
        write_json(&f.staging.paths.run, &state).unwrap();
        assert!(f.staging.stop_scope(foreign, || panic!("invalid scope must not dispatch Stop"))
            .unwrap_err().to_string().contains("invalid S2MM scope name"));
        assert!(f.staging.recover_pending_with(|| false).is_err());
        assert!(f.staging.paths.run.exists());
    }

    #[test]
    fn recovery_cannot_enter_while_another_instance_prepares_staging() {
        let f = fixture("prepare-lock");
        let operation = f.staging.lock_operation().unwrap();
        f.staging.begin_vfs(&f.game).unwrap();
        let other = Staging::new(&f.staging.data, &f.staging.overwrite);

        assert!(other.recover_pending_with(|| false).is_err());
        assert!(f.staging.paths.run.exists());

        drop(operation);
        other.recover_pending_with(|| false).unwrap();
        assert!(!f.staging.paths.run.exists());
    }

    #[test]
    #[ignore = "requires a running systemd user manager"]
    fn restart_recovery_detects_a_scope_member_without_environment_or_fds() {
        let f = fixture("scope-restart");
        let operation = f.staging.lock_operation().unwrap();
        f.staging.begin_vfs(&f.game).unwrap();
        let mut command = Command::new("/usr/bin/python3");
        command.args(["-c", concat!(
            "import os, sys; ",
            "assert os.getcwd() == sys.argv[1]; ",
            "assert sys.argv[2] == '$HOME'; ",
            "assert os.environ['S2MM_TEST_LITERAL'] == '${HOME}'; ",
            "assert 'PATH' not in os.environ; ",
            "os.closerange(3, 65536); os.execve('/usr/bin/sleep', ['sleep', '30'], {})"
        )])
            .arg(&f.game)
            .arg("$HOME")
            .env("S2MM_TEST_LITERAL", "${HOME}")
            .env_remove("PATH")
            .current_dir(&f.game);
        let mut child = f.staging.spawn_session(command, RunKind::Tool, None, None).unwrap();
        drop(operation);
        let exe = format!("/proc/{}/exe", child.id());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !std::fs::read_link(&exe).is_ok_and(|path| path.ends_with("sleep")) {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("scope payload did not exec sleep");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let other = Staging::new(&f.staging.data, &f.staging.overwrite);
        assert!(other.lock_run().unwrap().is_some(), "the registered payload kept the launch lock");
        let recovery = other.recover_pending_with(|| false);
        let scope = other.load_run_state().unwrap().unwrap().process_scope.unwrap();
        assert!(other.stop_scope(&scope, || {}).unwrap());
        assert!(!other.stop_scope(&scope, || panic!("inactive scope must not dispatch Stop")).unwrap());
        child.wait().unwrap();
        assert!(recovery.is_err(), "recovery removed staging under a live process");
        assert!(other.paths.run.exists());
        other.recover_pending_with(|| false).unwrap();
    }

    #[test]
    fn recovery_holds_the_lock_while_validating_cleanup() {
        let f = fixture("recover-lock");
        f.staging.begin_vfs(&f.game).unwrap();
        let competing_launch = std::fs::File::open(&f.staging.paths.lock).unwrap();

        f.staging.recover_pending_with(|| {
            assert!(matches!(competing_launch.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
            false
        }).unwrap();
        assert!(!f.staging.paths.run.exists());
    }

    #[test]
    fn vfs_run_mode_serializes_as_vfs_and_recovery_uses_vfs_finish() {
        let f = fixture("vfs-mode");
        assert_eq!(serde_json::to_value(RunMode::Vfs).unwrap(), serde_json::json!("vfs"));
        let work = crate::staging::farm::make_work(&f.data, "vfs-mode").unwrap();
        std::fs::write(work.join("marker"), b"runtime").unwrap();
        let session = crate::vfs::session::VfsSession {
            game: f.game.to_string_lossy().into_owned(),
            upper: f.overwrite.to_string_lossy().into_owned(),
            work: work.to_string_lossy().into_owned(),
            layers: vec![],
            started_at: 1,
            origins: Default::default(),
            upper_before: Default::default(),
        };
        session.save(&f.data).unwrap();
        let session_path = crate::vfs::session::VfsSession::path(&f.data);
        assert!(session_path.is_file());
        f.staging.begin_vfs(&f.game).unwrap();
        let state = f.staging.load_run_state().unwrap().unwrap();
        assert_eq!(state.mode, RunMode::Vfs);
        f.staging.recover_pending_with(|| false).unwrap();
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        assert!(!work.exists());
        assert!(f.staging.load_run_state().unwrap().is_none());
    }

    #[test]
    fn a_reused_pid_does_not_make_an_identified_session_live() {
        use std::os::unix::process::CommandExt;
        let f = fixture("reused-pid");
        f.staging.begin_vfs(&f.game).unwrap();
        let mut unrelated = std::process::Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        let mut state = serde_json::to_value(f.staging.load_run_state().unwrap().unwrap()).unwrap();
        state["pid"] = serde_json::json!(unrelated.id());
        state["processToken"] = serde_json::json!(uuid::Uuid::new_v4().simple().to_string());
        write_json(&f.staging.paths.run, &state).unwrap();

        let recovery = f.staging.recover_pending_with(|| false);
        let still_running = unrelated.try_wait().unwrap().is_none();
        unrelated.kill().unwrap();
        unrelated.wait().unwrap();
        recovery.unwrap();
        assert!(still_running);
    }
}
