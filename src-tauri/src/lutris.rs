//! Importing the game profile and launching with Proton on Linux.
//!
//! The profile (prefix, runner, executable, environment and DLL overrides) is
//! imported from one Lutris entry so that a Run no longer depends on Lutris;
//! the import itself only reads. The launcher switch lands in 0.4.0-b PR2 —
//! until then the run path still resolves through `runtime_for_root`.

use crate::model::GameProfile;
use crate::tr;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Flatpak application ID of Lutris.
const FLATPAK_ID: &str = "net.lutris.Lutris";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LutrisGame {
    pub id: u64,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub runner: String,
    /// Lutris' install directory; for GOG/Epic installs this is usually the Wine prefix.
    #[serde(default)]
    pub directory: Option<String>,
    /// True when the game came from the Flatpak build (launch via `flatpak run`).
    #[serde(default)]
    pub flatpak: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Backend {
    System,
    Flatpak,
}

impl Backend {
    fn command(self) -> Command {
        let mut cmd = match self {
            Backend::System => Command::new("lutris"),
            Backend::Flatpak => {
                let mut cmd = Command::new("flatpak");
                cmd.args(["run", FLATPAK_ID]);
                cmd
            }
        };
        sanitize(&mut cmd);
        cmd
    }

    fn installed(self) -> bool {
        match self {
            Backend::System => command_in_path("lutris"),
            Backend::Flatpak => flatpak_app_installed(),
        }
    }
}

/// AppImage wrappers export library and Python paths that would leak into
/// Lutris' own Python runtime and break it. Clear them for the child process.
pub(crate) fn sanitize(cmd: &mut Command) {
    crate::util::strip_appimage_env(cmd);
}

fn command_in_path(program: &str) -> bool {
    wine_in_path_for(program).is_some()
}

/// Absolute path of a program on `PATH`.
fn wine_in_path_for(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(program)).find(|path| path.is_file()))
}

/// Labels Lutris uses for a system-wide Wine instead of a runner directory.
fn is_system_wine_label(version: &str) -> bool {
    matches!(version, "system" | "winehq-devel" | "winehq-staging" | "wine-development" | "custom" | "ge-proton")
}

/// Absolute `wine` from `PATH`, used only when Lutris configured no runner.
fn wine_in_path() -> Option<PathBuf> {
    wine_in_path_for("wine")
}

fn flatpak_app_installed() -> bool {
    if !command_in_path("flatpak") {
        return false;
    }
    Command::new("flatpak")
        .args(["info", FLATPAK_ID])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn run_uri(id: u64) -> String {
    format!("lutris:rungameid/{id}")
}

/// Lists installed Lutris games, preferring the native installation and falling
/// back to the Flatpak build.
pub fn installed_games() -> Result<Vec<LutrisGame>> {
    let mut errors = Vec::new();
    let mut empty = None;
    for backend in [Backend::System, Backend::Flatpak] {
        if !backend.installed() {
            continue;
        }
        match list_games(backend) {
            Ok(mut games) => {
                for game in &mut games {
                    game.flatpak = backend == Backend::Flatpak;
                }
                games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                if games.is_empty() {
                    // A stale native installation can have an empty library while the
                    // Flatpak build holds the actual games.
                    empty.get_or_insert(games);
                    continue;
                }
                return Ok(games);
            }
            Err(e) => errors.push(e),
        }
    }
    if let Some(games) = empty {
        return Ok(games);
    }
    match errors.into_iter().next() {
        Some(e) => Err(e),
        None => bail!(tr!(
            "Lutris was not found. Install Lutris or choose a different launch method.", "Lutris не найден. Установите Lutris или выберите другой способ запуска."
        )),
    }
}

fn list_games(backend: Backend) -> Result<Vec<LutrisGame>> {
    let output = backend
        .command()
        .args(["--list-games", "--installed", "--json"])
        .output()
        .map_err(|e| anyhow!(tr!("Could not start Lutris: {e}", "Не удалось запустить Lutris: {e}", e = e)))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // Older Lutris versions print log lines around the JSON array.
    parse_json(&stdout).or_else(|_| parse_table(&stdout))
}

fn parse_json(text: &str) -> Result<Vec<LutrisGame>> {
    let start = text.find('[').ok_or_else(|| anyhow!("no JSON array"))?;
    let end = text.rfind(']').ok_or_else(|| anyhow!("no JSON array"))?;
    if end < start {
        bail!("invalid JSON array");
    }
    Ok(serde_json::from_str(&text[start..=end])?)
}

fn parse_table(text: &str) -> Result<Vec<LutrisGame>> {
    let mut games = Vec::new();
    for line in text.lines() {
        let columns: Vec<&str> = line.split('|').map(str::trim).collect();
        if columns.len() < 5 {
            continue;
        }
        let Ok(id) = columns[0].parse::<u64>() else { continue };
        let value = |s: &str| (!s.is_empty() && s != "-").then(|| s.to_string());
        games.push(LutrisGame {
            id,
            name: columns[1].to_string(),
            slug: columns[2].to_string(),
            runner: value(columns[3]).unwrap_or_default(),
            directory: value(columns[4]),
            flatpak: false,
        });
    }
    if games.is_empty() {
        bail!("no games in table output");
    }
    Ok(games)
}

/// The result of scanning the Lutris library. `matchedId` is set when one of
/// the entries belongs to the currently selected game folder.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LutrisDiscovery {
    pub games: Vec<LutrisGame>,
    pub matched_id: Option<u64>,
}

/// Lists Lutris games and optionally matches one against the game folder.
pub fn discover(root: Option<&Path>) -> Result<LutrisDiscovery> {
    let games = installed_games()?;
    let matched_id = root.and_then(|root| find_for_root(&games, root)).map(|game| game.id);
    Ok(LutrisDiscovery { games, matched_id })
}

/// Finds the Lutris entry that belongs to a game folder. `directory` is
/// normally the install folder or the Wine prefix, so either side can be the
/// ancestor of the other.
pub fn find_for_root(games: &[LutrisGame], root: &Path) -> Option<LutrisGame> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut best: Option<(u8, &LutrisGame)> = None;
    for game in games {
        let Some(score) = directory_score(&root, game) else { continue };
        let named = is_stalker(&game.name) || is_stalker(&game.slug);
        let score = score + if named { 0 } else { 10 };
        if best.map(|(current, _)| score < current).unwrap_or(true) {
            best = Some((score, game));
        }
    }
    best.map(|(_, game)| game.clone())
        .or_else(|| games.iter().find(|game| is_stalker(&game.name) || is_stalker(&game.slug)).cloned())
}

fn directory_score(root: &Path, game: &LutrisGame) -> Option<u8> {
    let directory = game.directory.as_deref().filter(|d| !d.is_empty())?;
    let directory = Path::new(directory);
    let directory = directory.canonicalize().unwrap_or_else(|_| directory.to_path_buf());
    if directory == root {
        Some(0)
    } else if root.starts_with(&directory) {
        Some(1)
    } else if directory.starts_with(root) {
        Some(2)
    } else {
        None
    }
}

fn is_stalker(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("stalker") || name.contains("s.t.a.l.k.e.r")
}

/// Candidate folders that contain Lutris' per-game YAML configs.
#[cfg(not(windows))]
fn config_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));
    let mut dirs = Vec::new();
    if let Some(data) = data {
        dirs.push(data.join("lutris/games"));
    }
    if let Some(config) = config {
        dirs.push(config.join("lutris/games"));
    }
    if let Some(home) = home {
        dirs.push(home.join(".var/app/net.lutris.Lutris/config/lutris/games"));
        dirs.push(home.join(".var/app/net.lutris.Lutris/data/lutris/games"));
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
struct GameConfig {
    exe: Option<String>,
    prefix: Option<String>,
    wine_version: Option<String>,
    overrides: BTreeMap<String, String>,
    env: BTreeMap<String, String>,
    mangohud: bool,
}

/// Reads the top-level `game:` block of a Lutris game YAML. Installer/script
/// configs have their `game` section nested under `script:` and are ignored.
#[cfg(not(windows))]
fn parse_game_config(text: &str) -> Option<GameConfig> {
    let mut config = GameConfig::default();
    let mut in_game = false;
    let mut in_system = false;
    let mut in_wine = false;
    let mut in_overrides = false;
    let mut in_env = false;
    let mut setup = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            let key = trimmed.split_once(':').map(|(key, _)| key.trim()).unwrap_or(trimmed);
            if matches!(key, "script" | "installer" | "game_slug") {
                setup = true;
            }
            in_game = trimmed == "game:";
            in_system = trimmed == "system:";
            in_wine = trimmed == "wine:";
            in_overrides = false;
            in_env = false;
            continue;
        }
        if in_game {
            let Some((key, value)) = trimmed.split_once(':') else { continue };
            match key.trim() {
                "exe" if config.exe.is_none() => config.exe = yaml_value(value),
                "prefix" if config.prefix.is_none() => config.prefix = yaml_value(value),
                _ => {}
            }
        } else if in_system {
            if trimmed == "env:" {
                in_env = true;
                continue;
            }
            if in_env && indent > 2 {
                if let Some((key, value)) = trimmed.split_once(':') {
                    if let Some(value) = yaml_value(value) {
                        config.env.insert(key.trim().to_string(), value);
                    }
                }
                continue;
            }
            in_env = false;
            if let Some((key, value)) = trimmed.split_once(':') {
                if key.trim() == "mangohud" {
                    config.mangohud = matches!(value.trim(), "true" | "yes" | "1");
                }
            }
        } else if in_wine {
            if trimmed == "overrides:" {
                in_overrides = true;
                continue;
            }
            if in_overrides && indent > 2 {
                if let Some((key, value)) = trimmed.split_once(':') {
                    if let Some(value) = yaml_value(value) {
                        config.overrides.insert(key.trim().to_string(), value);
                    }
                }
                continue;
            }
            in_overrides = false;
            let Some((key, value)) = trimmed.split_once(':') else { continue };
            if key.trim() == "version" && config.wine_version.is_none() {
                config.wine_version = yaml_value(value);
            }
        }
    }
    if setup {
        return None;
    }
    config.exe.as_ref()?;
    Some(config)
}

#[cfg(not(windows))]
fn yaml_value(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value == "null" || value == "~" {
        return None;
    }
    Some(value.trim_matches(|c| c == '\'' || c == '"').to_string())
}

#[cfg(not(windows))]
fn expand_home(value: &str) -> PathBuf {
    if let Some(rest) = value.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(value)
}

#[cfg(not(windows))]
fn resolve_exe(config: &GameConfig) -> Option<PathBuf> {
    let exe = expand_home(config.exe.as_deref()?);
    if exe.is_absolute() {
        return Some(exe);
    }
    let prefix = config.prefix.as_deref().map(expand_home)?;
    let raw = exe.to_string_lossy().replace('\\', "/");
    let raw = raw
        .strip_prefix("drive_c/")
        .or_else(|| raw.strip_prefix("C:/"))
        .or_else(|| raw.strip_prefix("c:/"))
        .unwrap_or(&raw);
    Some(prefix.join("drive_c").join(raw))
}

#[cfg(not(windows))]
fn root_from_exe(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|path| path.join("Stalker2/Content/Paks").is_dir())
        .map(Path::to_path_buf)
        .or_else(|| exe.parent().and_then(find_root_under))
}

/// Fallback for configs that launch a `.lnk` or a launcher instead of the game
/// executable: find the shallowest `Stalker2/Content/Paks` below `start`.
#[cfg(not(windows))]
fn find_root_under(start: &Path) -> Option<PathBuf> {
    let mut best: Option<(u8, PathBuf)> = None;
    let walker = walkdir::WalkDir::new(start)
        .max_depth(6)
        .into_iter()
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            !(entry.depth() > 0
                && matches!(name.as_str(), "windows" | "programdata" | "users" | "$recycle.bin"))
        });
    for entry in walker.flatten() {
        if !entry.file_type().is_dir() || !entry.file_name().to_string_lossy().eq_ignore_ascii_case("Stalker2") {
            continue;
        }
        let game_dir = entry.path();
        if !game_dir.join("Content/Paks").is_dir() {
            continue;
        }
        let Some(root) = game_dir.parent() else { continue };
        let mut score = 10u8;
        if game_dir.join("Binaries/Win64").is_dir() || game_dir.join("Binaries/WinGDK").is_dir() {
            score = 0;
        }
        if game_dir.join("Content/Paks/pakchunk0-Windows.pak").is_file() {
            score = score.saturating_sub(1);
        }
        if root
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase().starts_with("dlc"))
            .unwrap_or(false)
        {
            score += 5;
        }
        if best.as_ref().map(|(best_score, _)| score < *best_score).unwrap_or(true) {
            best = Some((score, root.to_path_buf()));
        }
    }
    best.map(|(_, root)| root)
}

/// Game roots of all installed Lutris entries, used by the first-run game
/// detection. Reading the YAML files is cheap and does not start Lutris.
#[cfg(not(windows))]
pub fn installed_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push = |root: PathBuf| {
        if !roots.iter().any(|existing| existing == &root) {
            roots.push(root);
        }
    };
    for dir in config_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_yaml = path
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("yml") || ext.to_string_lossy().eq_ignore_ascii_case("yaml"))
                .unwrap_or(false);
            if !is_yaml {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some(config) = parse_game_config(&text) else { continue };
            if let Some(exe) = resolve_exe(&config) {
                if let Some(root) = root_from_exe(&exe) {
                    push(root);
                    continue;
                }
            }
            if let Some(prefix) = config.prefix.as_deref().map(expand_home) {
                if let Some(root) = find_root_under(&prefix.join("drive_c")) {
                    push(root);
                }
            }
        }
    }
    roots
}

/// The Lutris game YAML that belongs to a Stalker 2 game folder.
#[cfg(not(windows))]
pub fn config_for_root(root: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    for dir in config_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_yaml = path
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("yml") || ext.to_string_lossy().eq_ignore_ascii_case("yaml"))
                .unwrap_or(false);
            if !is_yaml {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some(config) = parse_game_config(&text) else { continue };
            let Some(exe) = resolve_exe(&config) else { continue };
            let Some(found) = root_from_exe(&exe) else { continue };
            let found = found.canonicalize().unwrap_or(found);
            if found == root {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(not(windows))]
#[derive(Clone, Debug)]
pub struct Runtime {
    pub prefix: PathBuf,
    pub wine: PathBuf,
    /// The executable Lutris starts (not the game's own launcher stub).
    pub exe: Option<PathBuf>,
    /// Lutris runner directory; the overlay launch runs `<runner>/proton run`.
    pub runner: Option<PathBuf>,
    /// DLL overrides configured for this game in Lutris.
    pub overrides: BTreeMap<String, String>,
    /// Extra environment variables from `system.env`.
    pub env: BTreeMap<String, String>,
}

#[cfg(not(windows))]
fn prefix_from_root(root: &Path) -> Option<PathBuf> {
    root.ancestors()
        .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("drive_c")))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

#[cfg(not(windows))]
fn runner_wine(version: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    let mut roots = Vec::new();
    if let Some(data) = data {
        roots.push(data.join("lutris/runners/wine"));
    }
    if let Some(home) = home {
        roots.push(home.join(".var/app/net.lutris.Lutris/data/lutris/runners/wine"));
    }
    for root in roots {
        let runner = root.join(version);
        for relative in ["files/bin/wine", "bin/wine", "dist/bin/wine"] {
            let path = runner.join(relative);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// Resolves the Wine prefix and runner used by the game's Lutris entry. Returns
/// `None` when no Lutris configuration belongs to this game.
#[cfg(not(windows))]
pub fn runtime_for_root(root: &Path) -> Result<Option<Runtime>> {
    let Some(config_path) = config_for_root(root) else { return Ok(None) };
    let text = std::fs::read_to_string(&config_path).with_context(|| {
        tr!(
            "Reading Lutris config: {}",
            "Чтение конфигурации Lutris: {}",
            config_path.display()
        )
    })?;
    let Some(config) = parse_game_config(&text) else { return Ok(None) };
    runtime_from_config(config, Some(root)).map(Some)
}

/// Builds the runtime for one parsed Lutris entry.
#[cfg(not(windows))]
fn runtime_from_config(config: GameConfig, root: Option<&Path>) -> Result<Runtime> {
    let prefix = config
        .prefix
        .as_deref()
        .map(expand_home)
        .or_else(|| root.and_then(prefix_from_root))
        .ok_or_else(|| {
            anyhow!(tr!(
                "No Wine prefix was found for this game.",
                "Не найден Wine-префикс для этой игры."
            ))
        })?;
    if !prefix.is_dir() {
        bail!(tr!(
            "Wine prefix not found: {}",
            "Wine-префикс не найден: {}",
            prefix.display()
        ));
    }
    let runner = config.wine_version.as_deref().and_then(runner_dir);
    // `system`, `winehq-*` and friends are not runner directories; only a
    // version that names a runner which is missing is an error.
    if let Some(version) = config.wine_version.as_deref() {
        if runner.is_none() && !is_system_wine_label(version) {
            bail!(tr!(
                "The configured runner \"{version}\" is not installed.",
                "Настроенный раннер \"{version}\" не установлен.",
                version = version
            ));
        }
    }
    let wine = config
        .wine_version
        .as_deref()
        .and_then(runner_wine)
        .or_else(wine_in_path)
        .ok_or_else(|| {
            anyhow!(tr!(
                "The Wine runner from the Lutris configuration was not found.",
                "Wine-раннер из конфигурации Lutris не найден."
            ))
        })?;
    Ok(Runtime {
        prefix,
        wine,
        exe: resolve_exe(&config),
        runner,
        overrides: config.overrides,
        env: config.env,
    })
}

/// True when the runner directory contains an executable `proton` script.
#[cfg(not(windows))]
pub fn proton_script_ready(runner: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(runner.join("proton"))
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// True when this profile can be launched with `proton run`.
#[cfg(not(windows))]
pub fn profile_proton_ready(profile: &GameProfile) -> bool {
    !profile.runner.is_empty()
        && Path::new(&profile.prefix).is_dir()
        && proton_script_ready(Path::new(&profile.runner))
}

/// Reads every Lutris game config that parses.
#[cfg(not(windows))]
fn read_configs() -> Vec<(PathBuf, GameConfig)> {
    let mut configs = Vec::new();
    for dir in config_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_yaml = path
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("yml") || ext.to_string_lossy().eq_ignore_ascii_case("yaml"))
                .unwrap_or(false);
            if !is_yaml {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if let Some(config) = parse_game_config(&text) {
                configs.push((path, config));
            }
        }
    }
    configs
}

/// How well a config matches a library entry. Higher is better; `None` means it
/// does not match at all.
fn config_score(config: &GameConfig, directory: &Path, slug: &str, path: &Path) -> Option<u8> {
    let directory = canonical(directory);
    let mut score = 0u8;
    if let Some(prefix) = config.prefix.as_deref().map(expand_home) {
        let prefix = canonical(&prefix);
        if prefix == directory {
            score += 2;
        } else if prefix.starts_with(&directory) || directory.starts_with(&prefix) {
            score += 1;
        }
    }
    if let Some(root) = resolve_exe(config).and_then(|exe| root_from_exe(&exe)) {
        let root = canonical(&root);
        if root == directory {
            score += 2;
        } else if root.starts_with(&directory) || directory.starts_with(&root) {
            score += 1;
        }
    }
    // A matching name is not enough: the config must describe this directory.
    if score == 0 {
        return None;
    }
    if !slug.is_empty() && stem_matches_slug(path, slug) {
        score += 4;
    }
    Some(score)
}

/// Lutris names configs `<slug>-<unix seconds>.yml`; a sibling slug such as
/// `stalker-2-heart-of-chernobyl` must not match `stalker-2`.
fn stem_matches_slug(path: &Path, slug: &str) -> bool {
    let Some(stem) = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()) else { return false };
    if stem == slug {
        return true;
    }
    stem.strip_prefix(slug)
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

/// Index of the newest config when every top candidate describes the same
/// prefix and game folder; `None` when they disagree.
fn newest_identical(top: &[(PathBuf, GameConfig, u8)]) -> Option<usize> {
    let signature = |config: &GameConfig| {
        let prefix = config.prefix.as_deref().map(expand_home).map(|path| canonical(&path));
        let root = resolve_exe(config).and_then(|exe| root_from_exe(&exe)).map(|root| canonical(&root));
        (prefix, root)
    };
    let first = signature(&top[0].1);
    // Without a resolved game folder two same-prefix configs cannot be told
    // apart, so the caller reports the ambiguity instead of guessing.
    if first.1.is_none() || !top.iter().all(|(_, config, _)| signature(config) == first) {
        return None;
    }
    top.iter()
        .enumerate()
        .max_by_key(|(_, (path, _, _))| stem_timestamp(path))
        .map(|(index, _)| index)
}

/// Lutris ids are unix seconds in the file name; 0 when there is no suffix.
fn stem_timestamp(path: &Path) -> u64 {
    path.file_stem()
        .and_then(|stem| stem.to_string_lossy().rsplit('-').next().map(str::to_owned))
        .and_then(|suffix| suffix.parse().ok())
        .unwrap_or(0)
}

/// Picks the config that describes this library entry. Several equally good
/// matches are an error: the user picked an entry, and readdir order must not
/// decide which prefix gets imported.
#[cfg(not(windows))]
fn select_config(game: &LutrisGame, configs: Vec<(PathBuf, GameConfig)>) -> Result<(PathBuf, GameConfig)> {
    let Some(directory) = game
        .directory
        .as_deref()
        .map(expand_home)
        .filter(|directory| !directory.to_string_lossy().trim().is_empty())
    else {
        bail!(tr!(
            "The Lutris entry has no install directory; open it once in Lutris first.",
            "У записи Lutris нет каталога установки; откройте игру один раз в Lutris."
        ));
    };
    let mut scored: Vec<(PathBuf, GameConfig, u8)> = configs
        .into_iter()
        .filter_map(|(path, config)| config_score(&config, &directory, &game.slug, &path).map(|score| (path, config, score)))
        .collect();
    let Some(best) = scored.iter().map(|(_, _, score)| *score).max() else {
        bail!(tr!(
            "No Lutris configuration matches {}. Import from a different entry or create one in Lutris.",
            "Ни одна конфигурация Lutris не подходит к {}. Импортируйте другую запись или создайте её в Lutris.",
            directory.display()
        ));
    };
    let mut top: Vec<(PathBuf, GameConfig, u8)> = scored.drain(..).filter(|(_, _, score)| *score == best).collect();
    if top.len() > 1 {
        // A reinstall leaves an older config with the same prefix behind; the
        // newer id is the current one. Different prefixes stay an error.
        if let Some(index) = newest_identical(&top) {
            let (path, config, _) = top.remove(index);
            return Ok((path, config));
        }
        let names: Vec<String> = top.iter().map(|(path, _, _)| path.display().to_string()).collect();
        bail!(tr!(
            "Several Lutris configurations match this game: {}. Remove the stale file.",
            "Несколько конфигураций Lutris подходят к этой игре: {}. Удалите устаревший файл.",
            names.join(", ")
        ));
    }
    let (path, config, _) = top.remove(0);
    Ok((path, config))
}

/// Canonicalises a path when possible, so symlinked and real paths compare.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Runtime of a specific Lutris library entry, used to import a profile the
/// user picked.
#[cfg(not(windows))]
pub fn runtime_for_game(id: u64) -> Result<Option<Runtime>> {
    let games = installed_games()?;
    let Some(game) = games.iter().find(|game| game.id == id) else { return Ok(None) };
    let (_, config) = select_config(game, read_configs())?;
    let root = resolve_exe(&config).and_then(|exe| root_from_exe(&exe));
    runtime_from_config(config, root.as_deref()).map(Some)
}

/// Maps a resolved Lutris runtime into the manager's own profile.
#[cfg(not(windows))]
pub fn profile_from_runtime(runtime: &Runtime, root: &Path, id: u64, now: u64) -> GameProfile {
    GameProfile {
        root: root.to_string_lossy().into_owned(),
        prefix: runtime.prefix.to_string_lossy().into_owned(),
        runner: runtime.runner.as_deref().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
        wine: runtime.wine.to_string_lossy().into_owned(),
        exe: runtime.exe.as_deref().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
        env: runtime.env.clone(),
        overrides: runtime.overrides.clone(),
        lutris_id: Some(id),
        imported_at: now,
    }
}

/// Imports one Lutris entry into a profile. Importing never writes to Lutris.
#[cfg(not(windows))]
pub fn import_profile(id: u64, now: u64) -> Result<GameProfile> {
    let runtime = runtime_for_game(id)?.ok_or_else(|| {
        anyhow!(tr!(
            "Lutris entry {id} was not found.",
            "Запись Lutris {id} не найдена."
        ))
    })?;
    let root = runtime
        .exe
        .as_deref()
        .and_then(root_from_exe)
        .ok_or_else(|| {
            anyhow!(tr!(
                "The game folder could not be derived from the Lutris entry.",
                "Не удалось определить папку игры по записи Lutris."
            ))
        })?;
    Ok(profile_from_runtime(&runtime, &root, id, now))
}

/// The Lutris runner directory (for example `runners/wine/GE-Proton11`).
#[cfg(not(windows))]
fn runner_dir(version: &str) -> Option<PathBuf> {
    let wine = runner_wine(version)?;
    wine.ancestors()
        .find(|path| path.parent().and_then(|parent| parent.file_name()).is_some_and(|name| name == "wine"))
        .map(Path::to_path_buf)
}


#[derive(Serialize, Deserialize, Default)]
struct OverrideState {
    #[serde(default)]
    config: Option<String>,
    #[serde(default)]
    added: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct OverrideReport {
    pub added: Vec<String>,
    pub conflicts: Vec<String>,
}

fn backup_once(config: &Path) -> Result<()> {
    let backup = PathBuf::from(format!("{}.s2mm-backup", config.display()));
    if !backup.exists() {
        std::fs::copy(config, &backup).with_context(|| {
            tr!(
                "Backing up Lutris configuration",
                "Резервное копирование конфигурации Lutris"
            )
        })?;
    }
    Ok(())
}

fn split_lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn join_lines(lines: &[String]) -> String {
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_content(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && !trimmed.starts_with('#')
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(quote).and_then(|value| value.strip_suffix(quote)) {
            return inner.to_string();
        }
    }
    value.to_string()
}

fn yaml_pair(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, value) = trimmed.split_once(':')?;
    Some((unquote(key.trim()), unquote(value.trim())))
}

fn find_wine(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .position(|line| indent_of(line) == 0 && line.trim_start().starts_with("wine:"))
}

fn block_end(lines: &[String], start: usize) -> usize {
    lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, line)| indent_of(line) == 0 && is_content(line))
        .map(|(index, _)| index)
        .unwrap_or(lines.len())
}

fn find_overrides(lines: &[String], wine: usize) -> Option<usize> {
    let end = block_end(lines, wine);
    lines
        .iter()
        .enumerate()
        .skip(wine + 1)
        .take(end.saturating_sub(wine + 1))
        .find(|(_, line)| {
            yaml_pair(line)
                .map(|(key, _)| key.eq_ignore_ascii_case("overrides"))
                .unwrap_or(false)
        })
        .map(|(index, _)| index)
}

fn overrides_end(lines: &[String], overrides: usize) -> usize {
    let indent = indent_of(&lines[overrides]);
    lines
        .iter()
        .enumerate()
        .skip(overrides + 1)
        .find(|(_, line)| !line.trim().is_empty() && indent_of(line) <= indent)
        .map(|(index, _)| index)
        .unwrap_or(lines.len())
}

fn override_value(text: &str, key: &str) -> Option<String> {
    let lines = split_lines(text);
    let wine = find_wine(&lines)?;
    let overrides = find_overrides(&lines, wine)?;
    let end = overrides_end(&lines, overrides);
    lines[overrides + 1..end].iter().find_map(|line| {
        let (found, value) = yaml_pair(line)?;
        found.eq_ignore_ascii_case(key).then_some(value)
    })
}

fn set_override(text: &str, key: &str, value: &str) -> String {
    let mut lines = split_lines(text);
    let Some(wine) = find_wine(&lines) else {
        if !lines.is_empty() && !lines.last().map(|line| line.trim().is_empty()).unwrap_or(false) {
            lines.push(String::new());
        }
        lines.push("wine:".into());
        lines.push("  overrides:".into());
        lines.push(format!("    {key}: {value}"));
        return join_lines(&lines);
    };

    // Normalize `wine: {}` / `wine: null` to a block before adding children.
    if yaml_pair(&lines[wine]).map(|(_, value)| !value.is_empty()).unwrap_or(false) {
        lines[wine] = "wine:".into();
    }
    let wine_end = block_end(&lines, wine);
    let Some(overrides) = find_overrides(&lines, wine) else {
        let mut at = wine_end;
        while at > wine + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, "  overrides:".into());
        lines.insert(at + 1, format!("    {key}: {value}"));
        return join_lines(&lines);
    };

    // Normalize `overrides: {}` / `overrides: null` to a block.
    if yaml_pair(&lines[overrides]).map(|(_, value)| !value.is_empty()).unwrap_or(false) {
        let indent = indent_of(&lines[overrides]);
        lines[overrides] = format!("{}overrides:", " ".repeat(indent));
    }
    let end = overrides_end(&lines, overrides);
    let mut entry_indent = indent_of(&lines[overrides]) + 2;
    for line in &lines[overrides + 1..end] {
        if is_content(line) {
            entry_indent = indent_of(line);
            break;
        }
    }
    let existing = lines[overrides + 1..end]
        .iter()
        .position(|line| yaml_pair(line).map(|(found, _)| found.eq_ignore_ascii_case(key)).unwrap_or(false));
    if let Some(offset) = existing {
        let index = overrides + 1 + offset;
        let indent = indent_of(&lines[index]);
        lines[index] = format!("{}{}: {}", " ".repeat(indent), key, value);
    } else {
        let mut at = end;
        while at > overrides + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, format!("{}{}: {}", " ".repeat(entry_indent), key, value));
    }
    join_lines(&lines)
}

fn remove_override(text: &str, key: &str) -> String {
    let mut lines = split_lines(text);
    let Some(wine) = find_wine(&lines) else { return text.to_string() };
    let Some(overrides) = find_overrides(&lines, wine) else { return text.to_string() };
    let end = overrides_end(&lines, overrides);
    let Some(offset) = lines[overrides + 1..end]
        .iter()
        .position(|line| yaml_pair(line).map(|(found, _)| found.eq_ignore_ascii_case(key)).unwrap_or(false))
    else {
        return text.to_string();
    };
    lines.remove(overrides + 1 + offset);
    let end = overrides_end(&lines, overrides);
    if !lines[overrides + 1..end].iter().any(|line| is_content(line)) {
        lines.remove(overrides);
        if overrides < lines.len() && lines[overrides].trim().is_empty() && overrides > 0 && lines[overrides - 1].trim().is_empty() {
            lines.remove(overrides);
        }
    }
    join_lines(&lines)
}

fn remove_managed(path: &Path, added: &BTreeMap<String, String>) -> Result<()> {
    let mut text = std::fs::read_to_string(path)?;
    let mut changed = false;
    for (key, value) in added {
        if override_value(&text, key).as_deref() == Some(value.as_str()) {
            text = remove_override(&text, key);
            changed = true;
        }
    }
    if changed {
        backup_once(path)?;
        crate::util::write_bytes(path, text.as_bytes()).with_context(|| {
            tr!(
                "Writing Lutris configuration",
                "Запись конфигурации Lutris"
            )
        })?;
    }
    Ok(())
}

/// Adds the desired DLL overrides to a Lutris game config. Existing values are
/// never overwritten; only missing keys and keys previously added by S2MM are
/// changed. `state_path` remembers what S2MM added so it can be removed later.
pub fn sync_overrides(config: &Path, desired: &BTreeMap<String, String>, state_path: &Path) -> Result<OverrideReport> {
    if !config.is_file() {
        bail!(tr!(
            "Lutris configuration not found: {path}",
            "Конфигурация Lutris не найдена: {path}",
            path = config.display()
        ));
    }
    let config_string = config.to_string_lossy().into_owned();
    let mut state: OverrideState = crate::util::read_json(state_path).unwrap_or_default();
    if state.config.as_deref() != Some(config_string.as_str()) {
        if let Some(previous) = state.config.as_deref().map(PathBuf::from) {
            if previous.is_file() {
                let _ = remove_managed(&previous, &state.added);
            }
        }
        state.config = Some(config_string);
        state.added.clear();
    }

    let mut text = std::fs::read_to_string(config).with_context(|| {
        tr!(
            "Reading Lutris configuration",
            "Чтение конфигурации Lutris"
        )
    })?;
    let mut changed = false;
    let stale: Vec<String> = state.added.keys().filter(|key| !desired.contains_key(*key)).cloned().collect();
    for key in stale {
        if let Some(value) = state.added.remove(&key) {
            if override_value(&text, &key).as_deref() == Some(value.as_str()) {
                text = remove_override(&text, &key);
                changed = true;
            }
        }
    }

    let mut conflicts = Vec::new();
    for (key, value) in desired {
        match override_value(&text, key) {
            Some(current) if current.eq_ignore_ascii_case(value) => {}
            Some(_) => {
                conflicts.push(key.clone());
                state.added.remove(key);
            }
            None => {
                text = set_override(&text, key, value);
                state.added.insert(key.clone(), value.clone());
                changed = true;
            }
        }
    }

    if changed {
        backup_once(config)?;
        crate::util::write_bytes(config, text.as_bytes()).with_context(|| {
            tr!(
                "Writing Lutris configuration",
                "Запись конфигурации Lutris"
            )
        })?;
    }
    crate::util::write_json(state_path, &state)?;
    Ok(OverrideReport { added: state.added.keys().cloned().collect(), conflicts })
}

/// Removes the overrides S2MM added previously.
pub fn cleanup_overrides(state_path: &Path) -> Result<()> {
    let Ok(state) = crate::util::read_json::<OverrideState>(state_path) else { return Ok(()) };
    if let Some(path) = state.config.as_deref().map(PathBuf::from) {
        if path.is_file() {
            remove_managed(&path, &state.added)?;
        }
    }
    let _ = std::fs::remove_file(state_path);
    Ok(())
}

/// Launches the Lutris entry with the given database ID.
pub fn launch(id: u64) -> Result<()> {
    let backend = launch_backend(id)?;
    let mut cmd = backend.command();
    cmd.arg(run_uri(id));
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(tr!(
            "Lutris was not found. Install Lutris or choose a different launch method.", "Lutris не найден. Установите Lutris или выберите другой способ запуска."
        )),
        Err(e) => Err(anyhow!(tr!(
            "Could not start Lutris: {e}", "Не удалось запустить Lutris: {e}",
            e = e
        ))),
    }
}

fn launch_backend(id: u64) -> Result<Backend> {
    let backends: Vec<Backend> = [Backend::System, Backend::Flatpak]
        .into_iter()
        .filter(|backend| backend.installed())
        .collect();
    match backends.as_slice() {
        [] => bail!(tr!(
            "Lutris was not found. Install Lutris or choose a different launch method.", "Lutris не найден. Установите Lutris или выберите другой способ запуска."
        )),
        [only] => Ok(*only),
        // Both installations exist: use the one whose library contains the ID.
        many => Ok(many
            .iter()
            .copied()
            .find(|backend| {
                list_games(*backend)
                    .map(|games| games.iter().any(|game| game.id == id))
                    .unwrap_or(false)
            })
            .unwrap_or(many[0])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: u64, name: &str, directory: Option<&str>) -> LutrisGame {
        LutrisGame {
            id,
            slug: format!("game-{id}"),
            name: name.into(),
            runner: "wine".into(),
            directory: directory.map(Into::into),
            flatpak: false,
        }
    }

    #[test]
    fn json_output_tolerates_log_noise() {
        let text = "Running Lutris 0.5.22\n[\n {\"id\":7,\"slug\":\"stalker-2\",\"name\":\"S.T.A.L.K.E.R. 2\",\"runner\":\"wine\",\"directory\":\"/games/stalker2\"}\n]\nShutting down Lutris";
        let games = parse_json(text).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, 7);
        assert_eq!(games[0].directory.as_deref(), Some("/games/stalker2"));
    }

    #[test]
    fn table_output_is_a_fallback() {
        let text = "  12 | S.T.A.L.K.E.R. 2 | stalker-2 | wine | /games/stalker2\n   3 | Other | other | - | -";
        let games = parse_table(text).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].runner, "wine");
        assert_eq!(games[1].directory, None);
        assert_eq!(games[1].runner, "");
    }

    #[test]
    fn matches_game_directory_and_name() {
        let games = vec![
            game(1, "Other", Some("/games/other")),
            game(2, "S.T.A.L.K.E.R. 2", Some("/games/stalker2")),
        ];
        let found = find_for_root(&games, Path::new("/games/stalker2/drive_c/GOG Games/STALKER 2")).unwrap();
        assert_eq!(found.id, 2);
        let by_name = find_for_root(&games, Path::new("/somewhere/else")).unwrap();
        assert_eq!(by_name.id, 2);
    }

    #[test]
    fn run_uri_uses_numeric_id() {
        assert_eq!(run_uri(42), "lutris:rungameid/42");
    }

    #[cfg(not(windows))]
    #[test]
    fn parses_lutris_game_config() {
        let text = "game:\n  exe: /games/STALKER2/Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe\n  prefix: /games/STALKER2\nsystem:\n  env: {}\n";
        let config = parse_game_config(text).unwrap();
        assert_eq!(
            config.exe.as_deref(),
            Some("/games/STALKER2/Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe")
        );
        assert_eq!(config.prefix.as_deref(), Some("/games/STALKER2"));
    }

    #[cfg(not(windows))]
    #[test]
    fn parses_overrides_env_and_runner_version() {
        let text = "game:\n  exe: /games/STALKER2/Stalker2.exe\n  prefix: /games/prefix\nsystem:\n  env:\n    FOO: bar\n  mangohud: true\nwine:\n  overrides:\n    dwmapi: n,b\n    winmm: b\n  version: GE-Proton11-12\n";
        let config = parse_game_config(text).unwrap();
        assert_eq!(config.wine_version.as_deref(), Some("GE-Proton11-12"));
        assert_eq!(config.overrides.get("dwmapi").map(String::as_str), Some("n,b"));
        assert_eq!(config.overrides.get("winmm").map(String::as_str), Some("b"));
        assert_eq!(config.env.get("FOO").map(String::as_str), Some("bar"));
        assert!(config.mangohud);
    }

    #[cfg(not(windows))]
    #[test]
    fn resolves_windows_exe_inside_prefix() {
        let config = GameConfig {
            exe: Some("C:/Games/STALKER2/Stalker2.exe".into()),
            prefix: Some("/prefix".into()),
            wine_version: None,
            ..GameConfig::default()
        };
        assert_eq!(
            resolve_exe(&config).unwrap(),
            PathBuf::from("/prefix/drive_c/Games/STALKER2/Stalker2.exe")
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_root_from_exe() {
        let root = std::env::temp_dir().join(format!("s2mm-lutris-root-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("Stalker2/Content/Paks")).unwrap();
        std::fs::create_dir_all(root.join("Stalker2/Binaries/Win64")).unwrap();
        let exe = root.join("Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe");
        assert_eq!(root_from_exe(&exe), Some(root.clone()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn ignores_setup_configs() {
        let setup = "game:\n  exe: /games/x/Launch.lnk\n  prefix: /games/x\ngame_slug: x\nname: X\nscript:\n  game:\n    exe: setup.exe\nslug: x-setup\n";
        assert!(parse_game_config(setup).is_none());
        let installed = "game:\n  exe: /games/x/Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe\n  prefix: /games/x\nwine:\n  overrides:\n    dwmapi: n,b\n";
        assert!(parse_game_config(installed).is_some());
    }

    #[cfg(not(windows))]
    #[test]
    fn parses_wine_version_and_prefix() {
        let config = "game:\n  exe: /games/x/Stalker2.exe\n  prefix: /games/x\nwine:\n  version: GE-Proton11-12-x86_64\n  overrides:\n    dwmapi: n,b\n";
        let parsed = parse_game_config(config).unwrap();
        assert_eq!(parsed.prefix.as_deref(), Some("/games/x"));
        assert_eq!(parsed.wine_version.as_deref(), Some("GE-Proton11-12-x86_64"));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_profile_carries_everything_a_run_needs() {
        let runtime = Runtime {
            prefix: PathBuf::from("/prefix"),
            wine: PathBuf::from("/runner/bin/wine"),
            exe: Some(PathBuf::from("/games/STALKER2/Stalker2-Win64-Shipping.exe")),
            runner: Some(PathBuf::from("/runner")),
            overrides: BTreeMap::from([("dwmapi".to_string(), "n,b".to_string())]),
            env: BTreeMap::from([("DXVK_HUD".to_string(), "fps".to_string())]),
        };
        let profile = profile_from_runtime(&runtime, Path::new("/games/STALKER2"), 42, 1700);
        assert_eq!(profile.root, "/games/STALKER2");
        assert_eq!(profile.prefix, "/prefix");
        assert_eq!(profile.runner, "/runner");
        assert_eq!(profile.exe, "/games/STALKER2/Stalker2-Win64-Shipping.exe");
        assert_eq!(profile.lutris_id, Some(42));
        assert_eq!(profile.imported_at, 1700);
        assert_eq!(profile.overrides.get("dwmapi").map(String::as_str), Some("n,b"));
        assert_eq!(profile.env.get("DXVK_HUD").map(String::as_str), Some("fps"));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_plain_wine_runner_leaves_the_runner_empty() {
        let runtime = Runtime {
            prefix: PathBuf::from("/prefix"),
            wine: PathBuf::from("/wine/bin/wine"),
            exe: None,
            runner: None,
            overrides: BTreeMap::new(),
            env: BTreeMap::new(),
        };
        let profile = profile_from_runtime(&runtime, Path::new("/games"), 7, 1);
        assert!(profile.runner.is_empty(), "a plain Wine runner is not Proton");
        assert!(profile.exe.is_empty());
    }

    #[cfg(not(windows))]
    fn entry(id: u64, slug: &str, directory: Option<&str>) -> LutrisGame {
        LutrisGame {
            id,
            slug: slug.into(),
            name: "STALKER 2".into(),
            runner: "wine".into(),
            directory: directory.map(Into::into),
            flatpak: false,
        }
    }

    #[cfg(not(windows))]
    fn config(prefix: &str) -> GameConfig {
        GameConfig { prefix: Some(prefix.into()), ..GameConfig::default() }
    }

    #[cfg(not(windows))]
    #[test]
    fn selects_the_config_that_matches_the_entry() {
        let game = entry(7, "stalker-2", Some("/games/x"));
        let configs = vec![
            (PathBuf::from("/cfg/other-1.yml"), config("/games/y")),
            (PathBuf::from("/cfg/stalker-2-42.yml"), config("/games/x")),
        ];
        let (path, _) = select_config(&game, configs).unwrap();
        assert_eq!(path, PathBuf::from("/cfg/stalker-2-42.yml"));
    }

    #[cfg(not(windows))]
    #[test]
    fn refuses_to_guess_between_two_equally_good_configs() {
        let game = entry(9, "unknown", Some("/games/x"));
        let configs = vec![
            (PathBuf::from("/cfg/a.yml"), config("/games/x")),
            (PathBuf::from("/cfg/b.yml"), config("/games/x")),
        ];
        let error = select_config(&game, configs).unwrap_err().to_string();
        assert!(error.contains("Several"), "{error}");
    }

    #[cfg(not(windows))]
    #[test]
    fn a_slug_match_breaks_the_tie() {
        let game = entry(9, "stalker-2", Some("/games/x"));
        let configs = vec![
            (PathBuf::from("/cfg/other.yml"), config("/games/x")),
            (PathBuf::from("/cfg/stalker-2-9.yml"), config("/games/x")),
        ];
        let (path, _) = select_config(&game, configs).unwrap();
        assert_eq!(path, PathBuf::from("/cfg/stalker-2-9.yml"));
    }

    #[cfg(not(windows))]
    #[test]
    fn an_entry_without_a_directory_or_a_match_is_an_error() {
        let configs = || vec![(PathBuf::from("/cfg/a.yml"), config("/games/x"))];
        let error = select_config(&entry(1, "x", None), configs()).unwrap_err().to_string();
        assert!(error.contains("install directory"), "{error}");

        let error = select_config(&entry(1, "x", Some("/games/nowhere")), configs()).unwrap_err().to_string();
        assert!(error.contains("No Lutris configuration"), "{error}");
    }

    #[cfg(not(windows))]
    #[test]
    fn proton_readiness_requires_an_executable_script() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("s2mm-proton-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runner = dir.join("runner");
        std::fs::create_dir_all(&runner).unwrap();
        let profile = |runner: &Path| GameProfile {
            runner: runner.to_string_lossy().into_owned(),
            prefix: dir.to_string_lossy().into_owned(),
            ..GameProfile::default()
        };

        assert!(!profile_proton_ready(&profile(Path::new(""))), "no runner is not Proton");
        assert!(!profile_proton_ready(&profile(&runner)), "missing script");

        std::fs::write(runner.join("proton"), b"#!/bin/sh\n").unwrap();
        assert!(!profile_proton_ready(&profile(&runner)), "not executable");

        let mut permissions = std::fs::metadata(runner.join("proton")).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(runner.join("proton"), permissions).unwrap();
        assert!(profile_proton_ready(&profile(&runner)));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn a_slug_match_alone_does_not_qualify_a_config() {
        let game = entry(1, "stalker-2", Some("/games/current"));
        let configs = vec![(PathBuf::from("/cfg/stalker-2-100.yml"), config("/games/old"))];
        let error = select_config(&game, configs).unwrap_err().to_string();
        assert!(error.contains("No Lutris configuration"), "{error}");
    }

    #[test]
    fn a_sibling_slug_is_not_the_same_game() {
        assert!(!stem_matches_slug(Path::new("/cfg/stalker-2-heart-of-chernobyl-100.yml"), "stalker-2"));
        assert!(stem_matches_slug(Path::new("/cfg/stalker-2-100.yml"), "stalker-2"));
        assert!(stem_matches_slug(Path::new("/cfg/stalker-2.yml"), "stalker-2"));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_reinstall_duplicate_resolves_to_the_newest_config() {
        let root = std::env::temp_dir().join(format!("s2mm-lutris-dup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("Stalker2/Content/Paks")).unwrap();
        std::fs::create_dir_all(root.join("Stalker2/Binaries/Win64")).unwrap();
        let exe = root.join("Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe");
        std::fs::write(&exe, b"").unwrap();
        let duplicate = |path: &str| GameConfig {
            prefix: Some(root.parent().unwrap().to_string_lossy().into_owned()),
            exe: Some(exe.to_string_lossy().into_owned()),
            ..GameConfig::default()
        };

        let game = entry(9, "stalker-2", Some(&root.to_string_lossy()));
        let configs = vec![
            (PathBuf::from("/cfg/stalker-2-100.yml"), duplicate("/cfg/old")),
            (PathBuf::from("/cfg/stalker-2-200.yml"), duplicate("/cfg/new")),
        ];
        let (path, _) = select_config(&game, configs).unwrap();
        assert_eq!(path, PathBuf::from("/cfg/stalker-2-200.yml"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn an_empty_directory_is_not_a_match() {
        let error = select_config(&entry(1, "x", Some("")), vec![(PathBuf::from("/cfg/a.yml"), config("/games/x"))])
            .unwrap_err()
            .to_string();
        assert!(error.contains("install directory"), "{error}");
    }

    #[test]
    fn system_wine_labels_are_not_runner_directories() {
        assert!(is_system_wine_label("system"));
        assert!(is_system_wine_label("winehq-staging"));
        assert!(!is_system_wine_label("GE-Proton11-12-x86_64"));
    }

    #[test]
    fn a_profile_survives_a_json_round_trip() {
        let profile = GameProfile {
            root: "/games/x".into(),
            prefix: "/prefix".into(),
            runner: "/runner".into(),
            wine: "/runner/wine".into(),
            exe: "/games/x/game.exe".into(),
            env: BTreeMap::from([("A".into(), "1".into())]),
            overrides: BTreeMap::from([("dwmapi".into(), "n,b".into())]),
            lutris_id: Some(3),
            imported_at: 7,
        };
        let json = serde_json::to_string(&profile).unwrap();
        let back: GameProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(profile, back);
        let empty: GameProfile = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, GameProfile::default());
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_prefix_from_drive_c() {
        let root = Path::new("/games/x/drive_c/GOG Games/STALKER2");
        assert_eq!(prefix_from_root(root), Some(PathBuf::from("/games/x")));
    }

    #[cfg(not(windows))]
    #[test]
    fn manages_only_missing_overrides() {
        let dir = std::env::temp_dir().join(format!("s2mm-lutris-overrides-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("game.yml");
        let state = dir.join("lutris-overrides.json");
        let original = "game:\n  exe: /games/STALKER2/Stalker2/Binaries/Win64/Stalker2-Win64-Shipping.exe\n  prefix: /games/STALKER2\nsystem:\n  env: {}\nwine:\n  overrides:\n    dsound: n,b\n    dwmapi: n,b\n  version: GE-Proton11-12-x86_64\n";
        std::fs::write(&config, original).unwrap();
        let desired = BTreeMap::from([
            ("winmm".to_string(), "n,b".to_string()),
            ("dwmapi".to_string(), "n,b".to_string()),
        ]);
        let report = sync_overrides(&config, &desired, &state).unwrap();
        assert!(report.conflicts.is_empty());
        assert_eq!(report.added, vec!["winmm".to_string()]);
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("winmm: n,b"));
        assert!(text.contains("dsound: n,b"));
        assert!(text.contains("version: GE-Proton11-12-x86_64"));
        assert_eq!(text.matches("dwmapi:").count(), 1, "existing key must not be duplicated");
        assert!(PathBuf::from(format!("{}.s2mm-backup", config.display())).is_file());

        let again = sync_overrides(&config, &desired, &state).unwrap();
        assert_eq!(again.added, vec!["winmm".to_string()]);
        assert_eq!(std::fs::read_to_string(&config).unwrap(), text);

        cleanup_overrides(&state).unwrap();
        let cleaned = std::fs::read_to_string(&config).unwrap();
        assert!(!cleaned.contains("winmm:"));
        assert!(cleaned.contains("dsound: n,b"));
        assert!(cleaned.contains("dwmapi: n,b"));
        assert!(!state.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn keeps_conflicting_user_override() {
        let dir = std::env::temp_dir().join(format!("s2mm-lutris-conflict-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("game.yml");
        let state = dir.join("lutris-overrides.json");
        std::fs::write(&config, "wine:\n  overrides:\n    dwmapi: b\n").unwrap();
        let desired = BTreeMap::from([("dwmapi".to_string(), "n,b".to_string())]);
        let report = sync_overrides(&config, &desired, &state).unwrap();
        assert_eq!(report.conflicts, vec!["dwmapi".to_string()]);
        assert!(std::fs::read_to_string(&config).unwrap().contains("dwmapi: b"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
