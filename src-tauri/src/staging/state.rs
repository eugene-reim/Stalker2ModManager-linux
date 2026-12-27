//! Persistent VFS run state, execution and crash recovery.

use crate::tr;
use crate::util::{now, read_json, write_json};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub(crate) const RUN_STATE_VERSION: u32 = 1;

#[derive(Clone, Debug)]
pub struct StagingPaths {
    pub root: PathBuf,
    pub run: PathBuf,
    pub lock: PathBuf,
}

impl StagingPaths {
    pub fn new(data: &Path) -> Self {
        let root = data.join("staging");
        StagingPaths {
            run: root.join("run.json"),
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

/// How a run exposes mods. VFS is the only launch mode.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RunMode {
    /// Legacy mode-C run files are ignored and treated as VFS so recovery only
    /// clears leftover staging state.
    #[default]
    #[serde(alias = "deploy")]
    Vfs,
}

/// A VFS session that has been started but not finished.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    #[serde(default = "run_state_version")]
    pub version: u32,
    pub game_path: String,
    pub started_at: u64,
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
    /// Per-process VFS; persisted as `vfs` for the CLI and diagnostics.
    #[serde(default)]
    pub mode: RunMode,
}

impl Default for RunState {
    fn default() -> Self {
        RunState {
            version: RUN_STATE_VERSION,
            game_path: String::new(),
            started_at: 0,
            kind: RunKind::Game,
            tool_id: None,
            tool_name: None,
            pid: None,
            process_token: None,
            process_scope: None,
            process_started_at: 0,
            mode: RunMode::Vfs,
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StagingStatus {
    pub running: bool,
    /// A lock or run file is present, but no usable run state was found.
    pub stale_lock: bool,
    pub run: Option<RunState>,
}

/// UI-facing run state. Only `Owned` may be stopped by S2MM.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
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
pub fn classify_run(
    state: Option<&RunState>,
    game_running: bool,
    process_group_alive: bool,
) -> RunView {
    let Some(state) = state else {
        return if game_running {
            RunView::External {
                label: "Stalker 2".into(),
            }
        } else {
            RunView::None
        };
    };
    let (label, alive) = match state.kind {
        RunKind::Game => ("Stalker 2".to_string(), game_running || process_group_alive),
        RunKind::Tool => (
            state.tool_name.clone().unwrap_or_else(|| "Tool".into()),
            process_group_alive,
        ),
    };
    RunView::Owned {
        label,
        started_at: if state.process_started_at > 0 {
            state.process_started_at
        } else {
            state.started_at
        },
        owned: true,
        run_kind: state.kind,
        tool_id: state.tool_id.clone(),
        pid: state.pid,
        alive,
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
        lock.try_lock().with_context(|| {
            tr!(
                "Another S2MM operation is preparing or recovering staging. Try again.",
                "Другая операция S2MM готовит или восстанавливает staging. Повторите попытку."
            )
        })?;
        Ok(OperationLock(lock))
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

    /// Records a launched process (or a legacy PID when reading old runs).
    pub fn record_session(
        &self,
        kind: RunKind,
        tool_id: Option<String>,
        tool_name: Option<String>,
        pid: Option<u32>,
    ) -> Result<()> {
        let Some(mut state) = self.load_run_state()? else {
            bail!(tr!(
                "No staging run is active",
                "Нет активного staging-запуска"
            ));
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
            bail!(tr!(
                "No staging run is active",
                "Нет активного staging-запуска"
            ));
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
        let executable = PathBuf::from(
            std::env::var_os("S2MM_TEST_BINARY")
                .context("set S2MM_TEST_BINARY to the built S2MM executable")?,
        );
        let child = super::scope::spawn(
            &scope,
            &executable,
            &command,
            &lock.file,
            kind == RunKind::Tool,
        )?;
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
        let lock = RunLock {
            file: lock,
            handed_off: false,
        };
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
            let _lock = self
                .lock_run()
                .context("S2MM scope is still starting; retry Stop")?;
            return crate::game::stop_scope(scope, before_stop);
        }
        crate::game::stop_scope(scope, before_stop)
    }

    pub fn session_running(&self, state: &RunState) -> Result<bool> {
        let _lock = match self.lock_run() {
            Ok(lock) => lock,
            Err(error)
                if matches!(
                    error.downcast_ref(),
                    Some(std::fs::TryLockError::WouldBlock)
                ) =>
            {
                return Ok(true)
            }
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

    /// Rejects a new run while a VFS game or tool is still alive.
    pub fn ensure_run_stopped(&self) -> Result<()> {
        let _lock = self.lock_run()?;
        if let Some(state) = self.load_run_state()? {
            Self::ensure_state_stopped(&state, default_game_running())?;
        } else {
            ensure_game_stopped()?;
        }
        Ok(())
    }

    /// Finishes the current VFS run and clears its state.
    #[cfg(test)]
    pub fn finish_run(&self, game_path: &Path) -> Result<()> {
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
    ) -> Result<bool> {
        if !self.is_watched_run(watched)? {
            return Ok(false);
        }
        self.finish_run_locked(game_path)?;
        Ok(true)
    }

    pub(crate) fn finish_run_locked(&self, game_path: &Path) -> Result<()> {
        let _lock = self.lock_run()?;
        let Some(state) = self.load_run_state()? else {
            bail!(tr!(
                "No staging run is active",
                "Нет активного staging-запуска"
            ));
        };
        Self::ensure_state_stopped(&state, default_game_running())?;
        if !state.game_path.is_empty() && !same_path(Path::new(&state.game_path), game_path) {
            bail!(tr!(
                "Staging run belongs to a different game folder: {}",
                "Staging-запуск относится к другой папке игры: {}",
                state.game_path
            ));
        }
        crate::vfs::session::finish(&self.data, &self.overwrite)?;
        self.clear_vfs_state()?;
        Ok(())
    }

    /// Restores a run left behind by a crash. Safe to call repeatedly.
    #[cfg(test)]
    pub fn recover_pending(&self) -> Result<()> {
        self.recover_pending_with(default_game_running)
    }

    /// Testable recovery with an injected "game is running" predicate.
    #[cfg(test)]
    pub fn recover_pending_with(&self, is_game_running: impl Fn() -> bool) -> Result<()> {
        let _operation = self.lock_operation()?;
        self.recover_pending_locked_with(is_game_running)
    }

    pub(crate) fn recover_pending_locked(&self) -> Result<()> {
        self.recover_pending_locked_with(default_game_running)
    }

    pub(crate) fn recover_pending_locked_with(&self, is_game_running: impl Fn() -> bool) -> Result<()> {
        let lock = self.lock_run()?;
        let Some(state) = self.load_run_state()? else {
            // A crash between taking the lock and writing run.json leaves only a
            // stale lock. No run happened yet, so removing it is safe even
            // while the game is running: there is nothing to recover.
            if lock.is_some() {
                std::fs::remove_file(&self.paths.lock).with_context(|| {
                    tr!(
                        "Removing lock {}",
                        "Удаление блокировки {}",
                        self.paths.lock.display()
                    )
                })?;
            }
            return Ok(());
        };
        // Only a real pending run needs the game/tool to be stopped. Checking this
        // unconditionally made every startup during a game session report a
        // failed recovery even when there was nothing to recover.
        Self::ensure_state_stopped(&state, is_game_running())?;
        crate::vfs::session::finish(&self.data, &self.overwrite)?;
        self.clear_vfs_state()?;
        Ok(())
    }

    pub fn status(&self) -> Result<StagingStatus> {
        let run = self.load_run_state()?;
        let lock = self.paths.lock.exists();
        Ok(StagingStatus {
            running: run.is_some(),
            stale_lock: lock && run.is_none(),
            run,
        })
    }

    fn load_run_state(&self) -> Result<Option<RunState>> {
        if !self.paths.run.exists() {
            return Ok(None);
        }
        let state: RunState = read_json(&self.paths.run)?;
        Ok(Some(state))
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
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::join_rel;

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
        let root =
            std::env::temp_dir().join(format!("s2mm-staging-state-{tag}-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let overwrite = data.join("overwrite");
        let game = root.join("game");
        std::fs::create_dir_all(game.join("Stalker2/Content/Paks/~mods")).unwrap();
        std::fs::create_dir_all(&overwrite).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let staging = Staging::new(&data, &overwrite);
        Fixture {
            root,
            data,
            overwrite,
            game,
            staging,
        }
    }

    fn write(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = join_rel(root, rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn save_session(f: &Fixture, work: &Path) {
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
    }

    #[test]
    fn begin_vfs_refuses_second_run() {
        let f = fixture("double");
        f.staging.begin_vfs(&f.game).unwrap();
        let error = f.staging.begin_vfs(&f.game).unwrap_err();
        assert!(
            error.to_string().contains("already running"),
            "unexpected error: {error:#}"
        );
        f.staging.finish_run(&f.game).unwrap();
    }

    #[test]
    fn crash_between_begin_and_finish_recovers_and_is_idempotent() {
        let f = fixture("crash");
        let work = crate::staging::farm::make_work(&f.data, "crash").unwrap();
        std::fs::write(work.join("marker"), b"runtime").unwrap();
        save_session(&f, &work);
        let session_path = crate::vfs::session::VfsSession::path(&f.data);
        f.staging.begin_vfs(&f.game).unwrap();
        assert!(f.staging.paths.run.exists());
        assert!(f.staging.paths.lock.exists());

        f.staging.recover_pending().unwrap();
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        assert!(!work.exists());

        f.staging.recover_pending().unwrap();
        assert!(f.staging.load_run_state().unwrap().is_none());
    }

    #[test]
    fn stale_lock_is_removed_without_touching_the_game() {
        let f = fixture("lock");
        write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");
        write(&f.data, "staging/lock", b"stale");
        assert!(f.staging.status().unwrap().stale_lock);
        f.staging.recover_pending().unwrap();
        assert!(!f.staging.paths.lock.exists());
        assert_eq!(
            std::fs::read(f.game.join("Stalker2/Content/Paks/game.pak")).unwrap(),
            b"game"
        );
    }

    #[test]
    fn no_pending_run_does_not_fail_when_game_is_running() {
        let f = fixture("no-pending-running");
        write(&f.game, "Stalker2/Content/Paks/game.pak", b"game");

        // Starting S2MM while the game is already running must not report a
        // failed recovery when there is no staging run to recover.
        f.staging.recover_pending_with(|| true).unwrap();
        assert!(!f.staging.paths.lock.exists());
        assert_eq!(
            std::fs::read(f.game.join("Stalker2/Content/Paks/game.pak")).unwrap(),
            b"game"
        );
    }

    #[test]
    fn pending_run_refuses_recovery_while_game_is_running() {
        let f = fixture("pending-running");
        f.staging.begin_vfs(&f.game).unwrap();

        let error = f.staging.recover_pending_with(|| true).unwrap_err();
        assert!(
            error.to_string().contains("Stalker 2"),
            "unexpected error: {error:#}"
        );
        assert!(f.staging.paths.run.exists());
        assert!(f.staging.paths.lock.exists());
    }

    #[test]
    fn stale_lock_is_removed_even_when_game_is_running() {
        let f = fixture("stale-lock-running");
        write(&f.data, "staging/lock", b"stale");
        f.staging.recover_pending_with(|| true).unwrap();
        assert!(!f.staging.paths.lock.exists());
    }

    #[test]
    fn classifies_external_game_versus_owned_runs() {
        assert!(matches!(classify_run(None, false, false), RunView::None));
        assert!(matches!(
            classify_run(None, true, false),
            RunView::External { .. }
        ));

        let mut state = RunState::default();
        state.kind = RunKind::Game;
        state.started_at = 10;
        match classify_run(Some(&state), true, false) {
            RunView::Owned {
                label,
                started_at,
                owned,
                run_kind,
                alive,
                ..
            } => {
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
            RunView::Owned {
                label,
                started_at,
                run_kind,
                tool_id,
                pid,
                alive,
                ..
            } => {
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
        f.staging.begin_vfs(&f.game).unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        f.staging
            .record_session(
                RunKind::Tool,
                Some("tool".into()),
                Some("Sleep".into()),
                Some(child.id()),
            )
            .unwrap();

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
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        f.staging
            .record_session(RunKind::Game, None, None, Some(child.id()))
            .unwrap();
        let state = f.staging.load_run_state().unwrap().unwrap();
        let view = classify_run(Some(&state), false, true);
        let busy = f.staging.ensure_run_stopped();
        crate::game::stop_process_tree(child.id(), true).unwrap();
        child.wait().unwrap();
        f.staging.finish_run(&f.game).unwrap();

        assert!(busy.is_err());
        assert!(matches!(
            view,
            RunView::Owned {
                alive: true,
                run_kind: RunKind::Game,
                ..
            }
        ));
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

        assert!(!f
            .staging
            .finish_watched_run_locked(&f.game, &watched)
            .unwrap());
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
                    inherited
                        .set(unsafe { std::fs::File::from_raw_fd(duplicate) })
                        .unwrap();
                    return true;
                }
            }
            panic!("recovery did not hold the run lock");
        });
        assert!(inherited.get().is_some());
        f.staging.recover_pending_with(|| false).unwrap();
    }

    #[test]
    fn an_invalid_scope_record_cannot_stop_a_foreign_unit_or_recover_staging() {
        let f = fixture("invalid-scope");
        f.staging.begin_vfs(&f.game).unwrap();
        let mut state = f.staging.load_run_state().unwrap().unwrap();
        let foreign = "graphical-session.target";
        state.process_scope = Some(foreign.to_string());
        write_json(&f.staging.paths.run, &state).unwrap();
        assert!(f
            .staging
            .stop_scope(foreign, || panic!("invalid scope must not dispatch Stop"))
            .unwrap_err()
            .to_string()
            .contains("invalid S2MM scope name"));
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
        command
            .args([
                "-c",
                concat!(
                    "import os, sys; ",
                    "assert os.getcwd() == sys.argv[1]; ",
                    "assert sys.argv[2] == '$HOME'; ",
                    "assert os.environ['S2MM_TEST_LITERAL'] == '${HOME}'; ",
                    "assert 'PATH' not in os.environ; ",
                    "os.closerange(3, 65536); os.execve('/usr/bin/sleep', ['sleep', '30'], {})"
                ),
            ])
            .arg(&f.game)
            .arg("$HOME")
            .env("S2MM_TEST_LITERAL", "${HOME}")
            .env_remove("PATH")
            .current_dir(&f.game);
        let mut child = f
            .staging
            .spawn_session(command, RunKind::Tool, None, None)
            .unwrap();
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
        assert!(
            other.lock_run().unwrap().is_some(),
            "the registered payload kept the launch lock"
        );
        let recovery = other.recover_pending_with(|| false);
        let scope = other
            .load_run_state()
            .unwrap()
            .unwrap()
            .process_scope
            .unwrap();
        assert!(other.stop_scope(&scope, || {}).unwrap());
        assert!(!other
            .stop_scope(&scope, || panic!("inactive scope must not dispatch Stop"))
            .unwrap());
        child.wait().unwrap();
        assert!(
            recovery.is_err(),
            "recovery removed staging under a live process"
        );
        assert!(other.paths.run.exists());
        other.recover_pending_with(|| false).unwrap();
    }

    #[test]
    fn recovery_holds_the_lock_while_validating_cleanup() {
        let f = fixture("recover-lock");
        f.staging.begin_vfs(&f.game).unwrap();
        let competing_launch = std::fs::File::open(&f.staging.paths.lock).unwrap();

        f.staging
            .recover_pending_with(|| {
                assert!(matches!(
                    competing_launch.try_lock(),
                    Err(std::fs::TryLockError::WouldBlock)
                ));
                false
            })
            .unwrap();
        assert!(!f.staging.paths.run.exists());
    }

    #[test]
    fn vfs_run_recovery_uses_vfs_finish() {
        let f = fixture("vfs-mode");
        assert_eq!(
            serde_json::to_value(RunMode::Vfs).unwrap(),
            serde_json::json!("vfs")
        );
        let work = crate::staging::farm::make_work(&f.data, "vfs-mode").unwrap();
        std::fs::write(work.join("marker"), b"runtime").unwrap();
        save_session(&f, &work);
        let session_path = crate::vfs::session::VfsSession::path(&f.data);
        assert!(session_path.is_file());
        f.staging.begin_vfs(&f.game).unwrap();
        let state = f.staging.load_run_state().unwrap().unwrap();
        assert_eq!(state.game_path, f.game.to_string_lossy());
        assert_eq!(state.mode, RunMode::Vfs);
        f.staging.recover_pending_with(|| false).unwrap();
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        assert!(!work.exists());
        assert!(f.staging.load_run_state().unwrap().is_none());
    }

    #[test]
    fn legacy_deploy_mode_run_state_is_ignored_as_vfs() {
        let f = fixture("legacy-deploy-mode");
        let run = serde_json::json!({
            "version": 1,
            "gamePath": f.game.to_string_lossy(),
            "startedAt": 7,
            "fingerprint": "legacy-fingerprint",
            "baselineFiles": 4,
            "manifestFiles": 2,
            "createdDirs": ["Stalker2/Content/Paks/~mods/Legacy"],
            "mode": "deploy"
        });
        write(&f.data, "staging/run.json", run.to_string().as_bytes());
        write(&f.data, "staging/lock", b"stale");
        let manifest = write(&f.data, "staging/manifest.json", b"legacy manifest");
        let baseline = write(&f.data, "staging/baseline.json", b"legacy baseline");
        let deployed = write(
            &f.game,
            "Stalker2/Content/Paks/~mods/Legacy/mod.pak",
            b"legacy mod",
        );
        let base = write(&f.game, "Stalker2/Content/Paks/base.pak", b"base");
        let work = crate::staging::farm::make_work(&f.data, "legacy-deploy").unwrap();
        std::fs::write(work.join("marker"), b"runtime").unwrap();
        save_session(&f, &work);
        let session_path = crate::vfs::session::VfsSession::path(&f.data);
        assert!(session_path.is_file());

        let state = f
            .staging
            .load_run_state()
            .unwrap()
            .expect("legacy run state must load");
        assert_eq!(state.mode, RunMode::Vfs);
        assert_eq!(
            serde_json::to_value(state.mode).unwrap(),
            serde_json::json!("vfs")
        );

        f.staging.recover_pending_locked().unwrap();
        assert!(!f.staging.paths.run.exists());
        assert!(!f.staging.paths.lock.exists());
        assert!(!session_path.exists());
        assert!(!work.exists());
        assert!(manifest.is_file());
        assert!(baseline.is_file());
        assert_eq!(std::fs::read(&manifest).unwrap(), b"legacy manifest");
        assert_eq!(std::fs::read(&baseline).unwrap(), b"legacy baseline");
        assert_eq!(std::fs::read(&deployed).unwrap(), b"legacy mod");
        assert_eq!(std::fs::read(&base).unwrap(), b"base");
    }

    #[test]
    fn a_reused_pid_does_not_make_an_identified_session_live() {
        use std::os::unix::process::CommandExt;
        let f = fixture("reused-pid");
        f.staging.begin_vfs(&f.game).unwrap();
        let mut unrelated = std::process::Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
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
