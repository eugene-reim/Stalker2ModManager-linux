//! Game install detection, layout and launching.

use crate::tr;

use crate::model::{Platform, Settings};
use crate::util::hidden_command;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

pub const STEAM_APP_ID: &str = "1643320";
pub const STEAM_DIR: &str = "S.T.A.L.K.E.R. 2 Heart of Chornobyl";
pub const NEXUS_DOMAIN: &str = "stalker2heartofchornobyl";
pub const SHIPPING_EXES: [&str; 2] = ["Stalker2-Win64-Shipping.exe", "Stalker2-WinGDK-Shipping.exe"];
const STEAM_ROOT_PATHS: [&str; 4] = [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/data/Steam", ".steam/root"];

/// Proxy DLL names that can carry an ASI loader. dwmapi.dll is deliberately
/// absent: it is UE4SS, not an ASI loader.
pub const ASI_LOADER_NAMES: [&str; 13] = [
    "dsound.dll",
    "version.dll",
    "dinput8.dll",
    "winmm.dll",
    "winhttp.dll",
    "dxgi.dll",
    "d3d11.dll",
    "d3d12.dll",
    "xinput1_3.dll",
    "xinput9_1_0.dll",
    "nvapi64.dll",
    "hid.dll",
    "iphlpapi.dll",
];

/// Reads at most 32 MiB and looks for the Ultimate ASI Loader markers.
pub fn is_ultimate_asi_loader(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut data = Vec::new();
    if file.take(32 * 1024 * 1024).read_to_end(&mut data).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&data).to_lowercase();
    text.contains("isultimateasiloader") || text.contains("ultimate asi loader")
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectedInstall {
    pub path: String,
    pub platform: Platform,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub path: String,
    pub platform: Platform,
    pub valid: bool,
    /// Game-relative folders (forward slashes).
    pub binaries_dir: String,
    pub mods_dir: String,
    pub ue4ss_mods_dir: String,
    pub ue4ss_installed: bool,
    pub exe: Option<String>,
    pub config_dir: Option<String>,
    pub build: Option<String>,
}

impl GameInfo {
    pub fn root(&self) -> PathBuf {
        PathBuf::from(&self.path)
    }
    pub fn abs(&self, rel: &str) -> PathBuf {
        crate::util::join_rel(&self.root(), rel)
    }
}

/// Accepts the game root or its `Stalker2` subfolder and returns the root.
pub fn normalize_root(path: &Path) -> Option<PathBuf> {
    if path.join("Stalker2").join("Content").is_dir() {
        return Some(path.to_path_buf());
    }
    if path.join("Content").join("Paks").is_dir()
        && path.file_name().map(|n| n.eq_ignore_ascii_case("Stalker2")).unwrap_or(false)
    {
        return path.parent().map(|p| p.to_path_buf());
    }
    // Game Pass: <XboxGames>\S.T.A.L.K.E.R. 2- ...\Content\Stalker2
    if path.join("Content").join("Stalker2").join("Content").is_dir() {
        return Some(path.join("Content"));
    }
    None
}

pub fn guess_platform(root: &Path) -> Platform {
    let s = root.to_string_lossy().to_lowercase();
    if s.contains("steamapps") {
        Platform::Steam
    } else if s.contains("xboxgames") || root.join("gamelaunchhelper.exe").exists() || root.join("MicrosoftGame.config").exists() {
        Platform::GamePass
    } else if s.contains("gog") || root.join("goggame-1529799785.info").exists() {
        Platform::Gog
    } else if s.contains("epic") {
        Platform::Epic
    } else {
        Platform::Unknown
    }
}

/// Inspects a game folder without changing the active game location.
///
/// Use [`remember_location`] when `root` becomes the configured game.
pub fn inspect(root: &Path, settings: &Settings) -> GameInfo {
    let valid = root.join("Stalker2").join("Content").join("Paks").is_dir();
    let platform = match settings.platform {
        Platform::Unknown => guess_platform(root),
        p => p,
    };
    let location = location_for(root, settings);
    let bin_name = if root.join("Stalker2/Binaries/WinGDK").is_dir() && !root.join("Stalker2/Binaries/Win64").is_dir() {
        "WinGDK"
    } else {
        "Win64"
    };
    let binaries_dir = format!("Stalker2/Binaries/{bin_name}");
    let ue4ss_installed = root.join(&binaries_dir).join("ue4ss").is_dir();
    let ue4ss_mods_dir = if ue4ss_installed || !root.join(&binaries_dir).join("Mods").is_dir() {
        format!("{binaries_dir}/ue4ss/Mods")
    } else {
        format!("{binaries_dir}/Mods")
    };
    let exe = ["Stalker2.exe", "gamelaunchhelper.exe"]
        .iter()
        .map(|e| root.join(e))
        .chain(SHIPPING_EXES.iter().map(|e| root.join(&binaries_dir).join(e)))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned());

    GameInfo {
        path: root.to_string_lossy().into_owned(),
        platform,
        valid,
        binaries_dir,
        mods_dir: "Stalker2/Content/Paks/~mods".into(),
        ue4ss_mods_dir,
        ue4ss_installed,
        exe,
        config_dir: config_dir_for(platform, settings, &location).map(|p| p.to_string_lossy().into_owned()),
        build: steam_build(root),
    }
}

/// Steam Proton compatdata prefix for the Stalker 2 app id next to a Steam game root.
///
/// Accepts a `pfx/drive_c` layout first and falls back to a compatdata folder
/// that contains `drive_c` directly.
pub fn steam_compat_prefix(game_root: &Path) -> Option<PathBuf> {
    let steamapps = game_root.parent()?.parent()?;
    let compatdata = steamapps.join("compatdata").join(STEAM_APP_ID);
    let pfx = compatdata.join("pfx");
    if pfx.join("drive_c").is_dir() {
        Some(pfx)
    } else if compatdata.join("drive_c").is_dir() {
        Some(compatdata)
    } else {
        None
    }
}

struct GameLocation {
    root: PathBuf,
    prefix: Option<PathBuf>,
    platform: Platform,
}

#[cfg(not(test))]
static GAME_LOCATION: std::sync::RwLock<Option<GameLocation>> = std::sync::RwLock::new(None);

// Unit tests run in parallel with independent settings, so each test thread
// keeps its own active location instead of racing on process-global state.
#[cfg(test)]
std::thread_local! {
    static GAME_LOCATION: std::cell::RefCell<Option<GameLocation>> = const { std::cell::RefCell::new(None) };
}

fn with_location<R>(f: impl FnOnce(Option<&GameLocation>) -> R) -> R {
    #[cfg(not(test))]
    {
        match GAME_LOCATION.read() {
            Ok(location) => f(location.as_ref()),
            Err(_) => f(None),
        }
    }
    #[cfg(test)]
    {
        GAME_LOCATION.with(|location| f(location.borrow().as_ref()))
    }
}

#[cfg(test)]
fn location_snapshot() -> Option<GameLocation> {
    GAME_LOCATION.with(|location| {
        location.borrow().as_ref().map(|location| GameLocation {
            root: location.root.clone(),
            prefix: location.prefix.clone(),
            platform: location.platform,
        })
    })
}

#[cfg(test)]
fn restore_location(location: Option<GameLocation>) {
    GAME_LOCATION.with(|current| *current.borrow_mut() = location);
}

#[cfg(test)]
pub(crate) fn with_test_location<R>(root: &Path, settings: &Settings, f: impl FnOnce() -> R) -> R {
    let previous = location_snapshot();
    remember_location(root, settings);
    let result = f();
    restore_location(previous);
    result
}

fn location_for(root: &Path, settings: &Settings) -> GameLocation {
    let prefix = settings.game_profile.as_ref()
        .filter(|profile| Path::new(&profile.root) == root)
        .map(|profile| effective_prefix(Path::new(&profile.prefix)));
    let platform = match settings.platform {
        Platform::Unknown => guess_platform(root),
        p => p,
    };
    GameLocation { root: root.to_path_buf(), prefix, platform }
}

/// Sets the active game used by `local_appdata()` and `config_dir()`.
///
/// Call this only when `root` is (or becomes) the configured game, not for
/// read-only inspection of candidate installs.
pub fn remember_location(root: &Path, settings: &Settings) {
    let location = location_for(root, settings);
    #[cfg(not(test))]
    if let Ok(mut current) = GAME_LOCATION.write() {
        *current = Some(location);
    }
    #[cfg(test)]
    GAME_LOCATION.with(|current| *current.borrow_mut() = Some(location));
}

/// Effective Wine prefix root for a saved launch profile.
///
/// Accepts a direct Wine prefix containing `drive_c` and a Steam compatdata
/// folder containing `pfx/drive_c`; the latter resolves to `<prefix>/pfx`.
pub fn effective_prefix(prefix: &Path) -> PathBuf {
    if prefix.join("drive_c").is_dir() {
        prefix.to_path_buf()
    } else if prefix.join("pfx/drive_c").is_dir() {
        prefix.join("pfx")
    } else {
        prefix.to_path_buf()
    }
}

/// The game's `%LOCALAPPDATA%` inside a Wine prefix (Lutris/Bottles/Heroic) or the
/// Steam Proton prefix
/// (`steamapps/compatdata/1643320/pfx/drive_c/users/steamuser/AppData/Local`).
pub fn local_appdata() -> Option<PathBuf> {
    with_location(|location| local_appdata_at(location?))
}

/// Platform of the active game location, if a game was remembered.
pub fn active_platform() -> Option<Platform> {
    with_location(|location| location.map(|location| location.platform))
}

/// Host `%LOCALAPPDATA%` path for a saved launch profile.
///
/// Uses an existing user folder in the resolved prefix when present and falls
/// back to the conventional Steam user path so redirects can be computed
/// before the game has created its folders.
pub fn launch_local_appdata(prefix: &Path, root: &Path) -> PathBuf {
    let prefix = effective_prefix(prefix);
    appdata_in_prefix(&prefix)
        .or_else(|| wine_local_appdata(root))
        .unwrap_or_else(|| prefix.join("drive_c/users/steamuser/AppData/Local"))
}

/// Host `Saved` root for a local appdata folder.
pub fn saved_dir_at(local_appdata: &Path) -> PathBuf {
    local_appdata.join("Stalker2/Saved")
}

/// Host save folder for a given Unreal online subsystem name.
pub fn save_games_for_subsystem(local_appdata: &Path, subsystem: &str) -> PathBuf {
    saved_dir_at(local_appdata)
        .join(subsystem)
        .join("SaveGames")
}

/// Canonical Steam save folder (`Saved/STEAM/SaveGames`).
pub fn steam_save_games(local_appdata: &Path) -> PathBuf {
    save_games_for_subsystem(local_appdata, "STEAM")
}

/// Canonical Steam-free fallback save folder (`Saved/NULL/SaveGames`).
pub fn null_save_games(local_appdata: &Path) -> PathBuf {
    save_games_for_subsystem(local_appdata, "NULL")
}

/// Host save folder for the platform's Unreal online subsystem.
///
/// Steam launches use `Saved/STEAM/SaveGames`; other platforms stay on the
/// `Saved/NULL/SaveGames` fallback.
pub fn save_games_at(local_appdata: &Path, platform: Platform) -> PathBuf {
    if platform == Platform::Steam {
        steam_save_games(local_appdata)
    } else {
        null_save_games(local_appdata)
    }
}

fn local_appdata_at(location: &GameLocation) -> Option<PathBuf> {
    let GameLocation { root, prefix, .. } = location;
    if let Some(prefix) = prefix {
        return appdata_in_prefix(prefix);
    }
    if let Some(local) = wine_local_appdata(root) {
        return Some(local);
    }
    let steamapps = root.parent()?.parent()?;
    let p = steamapps
        .join("compatdata")
        .join(STEAM_APP_ID)
        .join("pfx/drive_c/users/steamuser/AppData/Local");
    p.is_dir().then_some(p)
}

/// The Wine prefix containing `root`, if the game lives inside `drive_c`.
fn wine_prefix(root: &Path) -> Option<PathBuf> {
    root.ancestors()
        .find(|p| p.join("drive_c").is_dir())
        .map(Path::to_path_buf)
}

/// `%LOCALAPPDATA%` inside a Wine prefix (Lutris, Bottles, Heroic, manual Wine).
fn wine_local_appdata(root: &Path) -> Option<PathBuf> {
    appdata_in_prefix(&wine_prefix(root)?)
}

fn appdata_in_prefix(prefix: &Path) -> Option<PathBuf> {
    let prefix = effective_prefix(prefix);
    let users = prefix.join("drive_c/users");
    let preferred = users.join("steamuser/AppData/Local");
    if preferred.is_dir() {
        return Some(preferred);
    }
    std::fs::read_dir(users)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join("AppData/Local"))
        .find(|path| path.is_dir())
}

/// `%LOCALAPPDATA%\Stalker2\Saved\Config\Windows` (Steam/GOG) or `...\WinGDK` (Game Pass).
pub fn config_dir(platform: Platform, settings: &Settings) -> Option<PathBuf> {
    if let Some(dir) = custom_config_dir(settings) {
        return Some(dir);
    }
    with_location(|location| config_dir_for(platform, settings, location?))
}

fn custom_config_dir(settings: &Settings) -> Option<PathBuf> {
    settings.config_dir.as_ref().filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn config_dir_for(platform: Platform, settings: &Settings, location: &GameLocation) -> Option<PathBuf> {
    if let Some(dir) = custom_config_dir(settings) {
        return Some(dir);
    }
    // Strictly by platform: an old Game Pass "WinGDK" folder next to a Steam install must
    // not catch the tweaks (the Steam build only reads "Windows").
    let base = local_appdata_at(location)?.join("Stalker2/Saved/Config");
    Some(base.join(if platform == Platform::GamePass { "WinGDK" } else { "Windows" }))
}

#[cfg(test)]
mod config_tests {
    use super::*;
    use std::sync::Mutex;

    static LOCATION_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn save_games_use_platform_online_subsystem() {
        let local = Path::new("/prefix/drive_c/users/steamuser/AppData/Local");
        assert_eq!(
            save_games_at(local, Platform::Steam),
            local.join("Stalker2/Saved/STEAM/SaveGames")
        );
        for platform in [
            Platform::Gog,
            Platform::GamePass,
            Platform::Epic,
            Platform::Unknown,
        ] {
            assert_eq!(
                save_games_at(local, platform),
                local.join("Stalker2/Saved/NULL/SaveGames"),
                "platform {platform:?}"
            );
        }
    }

    #[test]
    fn launch_local_appdata_resolves_existing_user_folder_and_falls_back() {
        let base =
            std::env::temp_dir().join(format!("s2mm-launch-appdata-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        let root = base.join("steamapps/common/Game");
        std::fs::create_dir_all(compat.join("pfx/drive_c")).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let fallback = compat.join("pfx/drive_c/users/steamuser/AppData/Local");
        assert_eq!(
            launch_local_appdata(&compat, &root),
            fallback,
            "fallback path must be deterministic before folders exist"
        );
        let custom = compat.join("pfx/drive_c/users/alice/AppData/Local");
        std::fs::create_dir_all(&custom).unwrap();
        assert_eq!(launch_local_appdata(&compat, &root), custom);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn config_location_follows_platform_even_before_folder_exists() {
        let _guard = LOCATION_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let mut settings = Settings::default();
        if local_appdata().is_some() {
            assert!(config_dir(Platform::Steam, &settings).unwrap().ends_with("Stalker2/Saved/Config/Windows"));
            assert!(config_dir(Platform::GamePass, &settings).unwrap().ends_with("Stalker2/Saved/Config/WinGDK"));
        }
        let custom = std::env::temp_dir().join("s2mm-custom-config");
        settings.config_dir = Some(custom.to_string_lossy().into_owned());
        assert_eq!(config_dir(Platform::Steam, &settings).unwrap(), custom);
        assert_eq!(config_dir(Platform::GamePass, &settings).unwrap(), custom);
    }

    #[test]
    fn wine_prefix_locates_local_appdata() {
        let prefix = std::env::temp_dir().join(format!("s2mm-prefix-{}", uuid::Uuid::new_v4()));
        let local = prefix.join("drive_c/users/steamuser/AppData/Local");
        std::fs::create_dir_all(&local).unwrap();
        let root = prefix.join("drive_c/Games/STALKER 2");
        std::fs::create_dir_all(root.join("Stalker2/Content/Paks")).unwrap();
        assert_eq!(wine_local_appdata(&root), Some(local));
        std::fs::remove_dir_all(&prefix).unwrap();
    }

    #[test]
    fn compatible_prefix_shapes_resolve_local_appdata_and_config_dir() {
        let _guard = LOCATION_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let base = std::env::temp_dir().join(format!("s2mm-prefix-shapes-{}", uuid::Uuid::new_v4()));
        let compat_root = base.join("steamapps/compatdata/1643320");
        let compat_local = compat_root.join("pfx/drive_c/users/steamuser/AppData/Local");
        let compat_game = base.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(&compat_local).unwrap();
        std::fs::create_dir_all(compat_game.join("Stalker2/Content/Paks")).unwrap();
        let previous = location_snapshot();
        let mut settings = Settings::default();
        settings.game_profile = Some(crate::model::GameProfile {
            root: compat_game.to_string_lossy().into_owned(),
            prefix: compat_root.to_string_lossy().into_owned(),
            ..crate::model::GameProfile::default()
        });
        remember_location(&compat_game, &settings);
        let info = inspect(&compat_game, &settings);
        let compat_config = compat_local.join("Stalker2/Saved/Config/Windows");
        assert_eq!(local_appdata(), Some(compat_local.clone()));
        assert_eq!(config_dir(Platform::Steam, &settings), Some(compat_config.clone()));
        assert_eq!(info.config_dir.as_deref(), Some(compat_config.to_string_lossy().as_ref()));

        let direct_prefix = base.join("wineprefix");
        let direct_local = direct_prefix.join("drive_c/users/steamuser/AppData/Local");
        let direct_game = base.join("gog/Stalker2");
        std::fs::create_dir_all(&direct_local).unwrap();
        std::fs::create_dir_all(direct_game.join("Stalker2/Content/Paks")).unwrap();
        settings.game_profile = Some(crate::model::GameProfile {
            root: direct_game.to_string_lossy().into_owned(),
            prefix: direct_prefix.to_string_lossy().into_owned(),
            ..crate::model::GameProfile::default()
        });
        remember_location(&direct_game, &settings);
        inspect(&direct_game, &settings);
        let direct_config = direct_local.join("Stalker2/Saved/Config/Windows");
        assert_eq!(local_appdata(), Some(direct_local.clone()));
        assert_eq!(config_dir(Platform::Gog, &settings), Some(direct_config));

        restore_location(previous);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn building_steam_profile_does_not_replace_active_game_location() {
        let _guard = LOCATION_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let base = std::env::temp_dir().join(format!("s2mm-profile-location-{}", uuid::Uuid::new_v4()));
        let configured_prefix = base.join("configured-wine");
        let configured_local = configured_prefix.join("drive_c/users/steamuser/AppData/Local");
        let configured_game = base.join("configured/Stalker2");
        std::fs::create_dir_all(&configured_local).unwrap();
        std::fs::create_dir_all(configured_game.join("Stalker2/Content/Paks")).unwrap();
        let mut settings = Settings::default();
        settings.game_profile = Some(crate::model::GameProfile {
            root: configured_game.to_string_lossy().into_owned(),
            prefix: configured_prefix.to_string_lossy().into_owned(),
            ..crate::model::GameProfile::default()
        });
        let previous = location_snapshot();
        remember_location(&configured_game, &settings);
        assert_eq!(local_appdata(), Some(configured_local.clone()));

        let steam_base = base.join("steam");
        let candidate_game = steam_base.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(candidate_game.join("Stalker2/Content/Paks")).unwrap();
        std::fs::write(candidate_game.join("Stalker2.exe"), b"").unwrap();
        std::fs::create_dir_all(steam_base.join("steamapps/compatdata/1643320/pfx/drive_c")).unwrap();
        let runner = steam_base.join("runners/GE-Proton");
        std::fs::create_dir_all(&runner).unwrap();

        crate::launcher::build_steam_profile(&candidate_game, &[runner]).unwrap();
        assert_eq!(local_appdata(), Some(configured_local.clone()));
        assert_eq!(config_dir(Platform::Gog, &settings), Some(configured_local.join("Stalker2/Saved/Config/Windows")));

        restore_location(previous);
        std::fs::remove_dir_all(&base).unwrap();
    }
}

/// Steam build id from the app manifest; used to notice game patches.
fn steam_build(root: &Path) -> Option<String> {
    let steamapps = root.parent()?.parent()?;
    let manifest = std::fs::read_to_string(steamapps.join(format!("appmanifest_{STEAM_APP_ID}.acf"))).ok()?;
    vdf_values(&manifest, "buildid").into_iter().next()
}

/// Extracts every `"key" "value"` pair for a given key from a VDF/ACF text.
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{}\"", key.to_lowercase());
    text.lines()
        .filter_map(|line| {
            let t = line.trim();
            if !t.to_lowercase().starts_with(&needle) {
                return None;
            }
            let rest = t[needle.len()..].trim();
            let v = rest.trim_matches('"');
            Some(v.replace("\\\\", "\\"))
        })
        .collect()
}

pub fn detect_installs() -> Vec<DetectedInstall> {
    let mut found: Vec<DetectedInstall> = Vec::new();
    let mut push = |p: PathBuf, platform: Platform| {
        if let Some(root) = normalize_root(&p) {
            let s = root.to_string_lossy().into_owned();
            if !found.iter().any(|f| f.path == s) {
                found.push(DetectedInstall { path: s, platform });
            }
        }
    };

    // Steam
    for lib in steam_libraries() {
        push(lib.join("steamapps/common").join(STEAM_DIR), Platform::Steam);
    }

    // Lutris (Linux): read the per-game configs instead of starting Lutris.
    for root in crate::lutris::installed_roots() {
        let platform = guess_platform(&root);
        push(root, platform);
    }

    found
}

pub(crate) fn steam_libraries() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in STEAM_ROOT_PATHS {
            roots.push(home.join(rel));
        }
    }
    let mut libs = Vec::new();
    for root in roots {
        if let Ok(text) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libs.extend(vdf_values(&text, "path").into_iter().map(PathBuf::from));
        }
        libs.push(root);
    }
    libs.sort();
    libs.dedup();
    libs
}

/// Steam client installation root under `home`, identified by its own
/// `steamapps/libraryfolders.vdf`. Library folders listed in that file are not
/// client roots.
pub(crate) fn steam_client_root_in(home: &Path) -> Option<PathBuf> {
    STEAM_ROOT_PATHS.iter().map(|rel| home.join(rel)).find(|root| root.join("steamapps/libraryfolders.vdf").is_file())
}

/// Steam client installation root for the current user, if discoverable.
pub(crate) fn steam_client_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    steam_client_root_in(&home)
}

#[cfg(test)]
mod steam_client_tests {
    use super::*;

    #[test]
    fn detects_only_a_steam_client_root_with_libraryfolders_vdf() {
        let home = std::env::temp_dir().join(format!("s2mm-steam-home-{}", uuid::Uuid::new_v4()));
        let client = home.join(".local/share/Steam");
        std::fs::create_dir_all(client.join("steamapps")).unwrap();
        std::fs::write(client.join("steamapps/libraryfolders.vdf"), "\"libraryfolders\"\n{}\n").unwrap();
        let library = home.join("Games/SteamLibrary");
        std::fs::create_dir_all(library.join("steamapps")).unwrap();
        std::fs::write(library.join("steamapps/libraryfolders.vdf"), "\"libraryfolders\"\n{}\n").unwrap();
        assert_eq!(steam_client_root_in(&home), Some(client));

        let incomplete = std::env::temp_dir().join(format!("s2mm-steam-incomplete-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(incomplete.join(".steam/steam/steamapps")).unwrap();
        let unrelated = incomplete.join("Games/SteamLibrary");
        std::fs::create_dir_all(unrelated.join("steamapps")).unwrap();
        std::fs::write(unrelated.join("steamapps/libraryfolders.vdf"), "\"libraryfolders\"\n{}\n").unwrap();
        assert_eq!(steam_client_root_in(&incomplete), None);
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::remove_dir_all(&incomplete).unwrap();
    }
}

/// PIDs of the game's shipping executables. Empty when the game is not running.
/// Under Proton the game shows up as a process whose command line names the exe.
pub fn running_pids() -> Vec<u32> {
    let Ok(rd) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut pids: Vec<u32> = rd
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_string_lossy().parse::<u32>().ok()?;
            let cmdline = std::fs::read(entry.path().join("cmdline")).ok()?;
            let cmdline = String::from_utf8_lossy(&cmdline).to_lowercase();
            if SHIPPING_EXES.iter().any(|exe| cmdline.contains(&exe.to_lowercase())) && process_alive(pid) {
                Some(pid)
            } else {
                None
            }
        })
        .collect();
    pids.sort_unstable();
    pids
}

pub fn is_running() -> bool {
    !running_pids().is_empty()
}

/// True while a process exists and is not a zombie. Linux reads /proc.
pub fn process_alive(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    let Some((_, rest)) = stat.rsplit_once(')') else { return false };
    !matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

pub(crate) fn require_scope_manager() -> Result<()> {
    let output = crate::util::external_command("systemctl").args(["--user", "show", "--property=Version", "--value"]).output();
    if output.is_ok_and(|output| output.status.success() && !output.stdout.is_empty()) {
        return Ok(());
    }
    bail!(tr!(
        "Starting this game or tool requires a running systemd user session.",
        "Для запуска этой игры или инструмента нужен работающий пользовательский сеанс systemd."
    ))
}

pub(crate) fn scope_running(unit: &str) -> Result<bool> {
    let id = unit.strip_prefix("s2mm-run-").and_then(|name| name.strip_suffix(".scope"));
    if !id.is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))) {
        bail!("invalid S2MM scope name");
    }
    let output = crate::util::external_command("systemctl")
        .args(["--user", "show", "--property=LoadState", "--property=ActiveState", "--", unit])
        .output()
        .context("query systemd user scope")?;
    if !output.status.success() {
        bail!("could not query S2MM scope: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let properties = std::str::from_utf8(&output.stdout)?;
    let load = properties.lines().find_map(|line| line.strip_prefix("LoadState="));
    let active = properties.lines().find_map(|line| line.strip_prefix("ActiveState="));
    match (load, active) {
        (Some("loaded" | "not-found"), Some("inactive")) => Ok(false),
        (Some("loaded"), Some("active" | "activating" | "deactivating" | "reloading" | "refreshing")) => Ok(true),
        _ => bail!("could not determine S2MM scope state: {properties}"),
    }
}

pub(crate) fn stop_scope(unit: &str, before_stop: impl FnOnce()) -> Result<bool> {
    if !scope_running(unit)? {
        return Ok(false);
    }
    let mut command = crate::util::external_command("systemctl");
    command.args(["--user", "stop", "--", unit]);
    before_stop();
    let output = command.output().context("stop systemd user scope")?;
    if scope_running(unit)? {
        bail!("S2MM scope is still running after Stop ({}): {}", output.status, String::from_utf8_lossy(&output.stderr).trim());
    }
    // Inactivity permits cleanup, but only an accepted Stop can be
    // attributed to this dispatch by the launcher watcher.
    Ok(output.status.success())
}

pub(crate) const RUN_TOKEN_ENV: &str = "S2MM_RUN_TOKEN";

fn has_run_token(pid: u32, marker: &[u8]) -> bool {
    std::fs::read(format!("/proc/{pid}/environ"))
        .is_ok_and(|env| env.split(|byte| *byte == 0).any(|entry| entry == marker))
}

fn owned_processes(marker: &[u8]) -> Result<Vec<u32>> {
    Ok(std::fs::read_dir("/proc")?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|&pid| has_run_token(pid, marker) && process_alive(pid))
        .collect())
}

pub(crate) fn session_pid(token: &str) -> Result<Option<u32>> {
    let marker = format!("{RUN_TOKEN_ENV}={token}");
    Ok(owned_processes(marker.as_bytes())?.into_iter().min())
}

pub(crate) fn stop_session(token: &str) -> Result<bool> {
    let marker = format!("{RUN_TOKEN_ENV}={token}");
    let mut pids = owned_processes(marker.as_bytes())?;
    if pids.is_empty() {
        return Ok(false);
    }
    for (signal, attempts) in [(libc::SIGTERM, 100), (libc::SIGKILL, 40)] {
        for attempt in 0..attempts {
            if attempt == 0 || signal == libc::SIGKILL {
                for &pid in &pids {
                    signal_session_member(pid, marker.as_bytes(), signal)?;
                }
            }
            pids = owned_processes(marker.as_bytes())?;
            if pids.is_empty() {
                return Ok(true);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    bail!(tr!(
        "The S2MM session processes could not be terminated.",
        "Процессы сессии S2MM не удалось завершить."
    ))
}

fn signal_session_member(pid: u32, marker: &[u8], signal: libc::c_int) -> Result<()> {
    // Pin the process before rechecking its token, so PID reuse cannot redirect
    // a signal to a process that replaced it after the check.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        return Err(error).context("open process handle");
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd as _) };
    if !has_run_token(pid, marker) {
        return Ok(());
    }
    let result = unsafe {
        libc::syscall(libc::SYS_pidfd_send_signal, fd.as_raw_fd(), signal, std::ptr::null::<libc::siginfo_t>(), 0)
    };
    if result < 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        return Err(error).context("signal owned process");
    }
    Ok(())
}

/// Tool processes are started in their own process group, so the group leader's
/// PID is also the group id.
pub fn process_group_alive(pgid: u32) -> bool {
    hidden_command("kill")
        .args(["-0", "--", &format!("-{pgid}")])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(test)]
fn signal(args: &[&str]) {
    let _ = hidden_command("kill").args(args).stderr(std::process::Stdio::null()).status();
}

#[cfg(test)]
fn signal_pid(pid: u32, signal_name: &str) {
    signal(&[signal_name, "--", &pid.to_string()]);
}

#[cfg(test)]
fn signal_group(pgid: u32, signal_name: &str) {
    signal(&[signal_name, "--", &format!("-{pgid}")]);
}

#[cfg(test)]
fn descendants(root: u32) -> Vec<u32> {
    use std::collections::HashMap;
    let Ok(rd) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut parents: HashMap<u32, u32> = HashMap::new();
    for entry in rd.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        let Some((_, rest)) = stat.rsplit_once(')') else { continue };
        let mut fields = rest.split_whitespace();
        let _state = fields.next();
        if let Some(ppid) = fields.next().and_then(|value| value.parse::<u32>().ok()) {
            parents.insert(pid, ppid);
        }
    }
    let mut out = Vec::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for (pid, ppid) in &parents {
            if *ppid == parent && *pid != root && !out.contains(pid) {
                out.push(*pid);
                frontier.push(*pid);
            }
        }
    }
    out
}

/// Terminates a process or its process group: SIGTERM first, then SIGKILL.
#[cfg(test)]
pub fn stop_process_tree(pid: u32, group: bool) -> Result<()> {
    if group {
        if !process_group_alive(pid) {
            return Ok(());
        }
        let mut targets = descendants(pid);
        targets.push(pid);
        signal_group(pid, "-TERM");
        for child in &targets {
            signal_pid(*child, "-TERM");
        }
        for _ in 0..100 {
            if !process_alive(pid) && targets.iter().all(|target| !process_alive(*target)) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        signal_group(pid, "-KILL");
        for child in &targets {
            signal_pid(*child, "-KILL");
        }
        for _ in 0..40 {
            if !process_alive(pid) && targets.iter().all(|target| !process_alive(*target)) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        bail!(tr!(
            "Process group {pid} could not be terminated.",
            "Группу процессов {pid} не удалось завершить.",
            pid = pid
        ));
    }

    if !process_alive(pid) {
        return Ok(());
    }
    let mut targets = descendants(pid);
    targets.push(pid);
    for target in &targets {
        signal_pid(*target, "-TERM");
    }
    for _ in 0..100 {
        if targets.iter().all(|target| !process_alive(*target)) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    for target in &targets {
        signal_pid(*target, "-KILL");
    }
    for _ in 0..40 {
        if targets.iter().all(|target| !process_alive(*target)) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    bail!(tr!(
        "Process {pid} could not be terminated.",
        "Процесс {pid} не удалось завершить.",
        pid = pid
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    #[test]
    fn detects_ultimate_asi_loader_signature() {
        let dir = std::env::temp_dir().join(format!("s2mm-asi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let loader = dir.join("dsound.dll");
        std::fs::write(&loader, b"MZ\x00Ultimate ASI Loader\x00IsUltimateASILoader").unwrap();
        assert!(is_ultimate_asi_loader(&loader));
        let not_loader = dir.join("version.dll");
        std::fs::write(&not_loader, b"MZ\x00UE4SS\x00version proxy").unwrap();
        assert!(!is_ultimate_asi_loader(&not_loader));
        assert!(!is_ultimate_asi_loader(&dir.join("missing.dll")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stops_a_spawned_process_tree() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("sleep 30 & wait")
            .process_group(0)
            .spawn()
            .unwrap();
        assert!(process_alive(child.id()));
        stop_process_tree(child.id(), false).unwrap();
        let _ = child.wait();
        assert!(!process_alive(child.id()));
    }

    #[test]
    fn discovers_steam_compat_prefix_from_game_root() {
        let root = std::env::temp_dir().join(format!("s2mm-steam-prefix-{}", uuid::Uuid::new_v4()));
        let game = root.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(&game).unwrap();
        assert_eq!(steam_compat_prefix(&game), None);

        let compat = root.join("steamapps/compatdata/1643320");
        std::fs::create_dir_all(compat.join("drive_c")).unwrap();
        assert_eq!(
            steam_compat_prefix(&game),
            Some(compat.clone()),
            "direct drive_c layout"
        );

        let pfx = compat.join("pfx");
        std::fs::create_dir_all(pfx.join("drive_c")).unwrap();
        assert_eq!(steam_compat_prefix(&game), Some(pfx), "pfx/drive_c layout");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn stops_a_spawned_process_group() {
        let mut child = Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        assert!(process_group_alive(child.id()));
        stop_process_tree(child.id(), true).unwrap();
        let _ = child.wait();
        assert!(!process_alive(child.id()));
    }
}
