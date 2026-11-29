//! Game install detection, layout and launching.

use crate::tr;

use crate::model::{LaunchMethod, Platform, Settings};
use crate::util::hidden_command;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const STEAM_APP_ID: &str = "1643320";
pub const STEAM_DIR: &str = "S.T.A.L.K.E.R. 2 Heart of Chornobyl";
pub const NEXUS_DOMAIN: &str = "stalker2heartofchornobyl";
pub const SHIPPING_EXES: [&str; 2] = ["Stalker2-Win64-Shipping.exe", "Stalker2-WinGDK-Shipping.exe"];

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

pub fn inspect(root: &Path, settings: &Settings) -> GameInfo {
    if let Ok(mut g) = GAME_ROOT.write() {
        *g = Some(root.to_path_buf());
    }
    let valid = root.join("Stalker2").join("Content").join("Paks").is_dir();
    let platform = match settings.platform {
        Platform::Unknown => guess_platform(root),
        p => p,
    };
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
        config_dir: config_dir(platform, settings).map(|p| p.to_string_lossy().into_owned()),
        build: steam_build(root),
    }
}

/// Game root of the last inspected install; on Linux it locates the Proton prefix.
static GAME_ROOT: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// The game's `%LOCALAPPDATA%` – on Windows the real one, on Linux the one inside a
/// Wine prefix (Lutris/Bottles/Heroic) or the Steam Proton prefix
/// (`steamapps/compatdata/1643320/pfx/drive_c/users/steamuser/AppData/Local`).
pub fn local_appdata() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("LOCALAPPDATA").ok().map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        let root = GAME_ROOT.read().ok()?.clone()?;
        if let Some(local) = wine_local_appdata(&root) {
            return Some(local);
        }
        let steamapps = root.parent()?.parent()?;
        let p = steamapps
            .join("compatdata")
            .join(STEAM_APP_ID)
            .join("pfx/drive_c/users/steamuser/AppData/Local");
        p.is_dir().then_some(p)
    }
}

/// The Wine prefix containing `root`, if the game lives inside `drive_c`.
#[cfg(not(windows))]
fn wine_prefix(root: &Path) -> Option<PathBuf> {
    root.ancestors()
        .find(|p| p.join("drive_c").is_dir())
        .map(Path::to_path_buf)
}

/// `%LOCALAPPDATA%` inside a Wine prefix (Lutris, Bottles, Heroic, manual Wine).
#[cfg(not(windows))]
fn wine_local_appdata(root: &Path) -> Option<PathBuf> {
    let users = wine_prefix(root)?.join("drive_c/users");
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
    if let Some(dir) = settings.config_dir.as_ref().filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    // Strictly by platform: an old Game Pass "WinGDK" folder next to a Steam install must
    // not catch the tweaks (the Steam build only reads "Windows").
    let base = local_appdata()?.join("Stalker2/Saved/Config");
    Some(base.join(if platform == Platform::GamePass { "WinGDK" } else { "Windows" }))
}

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn config_location_follows_platform_even_before_folder_exists() {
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

    #[cfg(not(windows))]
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
        let p = if cfg!(windows) { PathBuf::from(p.to_string_lossy().replace('/', "\\")) } else { p };
        if let Some(root) = normalize_root(&p) {
            let s = root.to_string_lossy().into_owned();
            if !found.iter().any(|f| if cfg!(windows) { f.path.eq_ignore_ascii_case(&s) } else { f.path == s }) {
                found.push(DetectedInstall { path: s, platform });
            }
        }
    };

    // Steam
    for lib in steam_libraries() {
        push(lib.join("steamapps/common").join(STEAM_DIR), Platform::Steam);
    }

    // Lutris (Linux): read the per-game configs instead of starting Lutris.
    #[cfg(not(windows))]
    for root in crate::lutris::installed_roots() {
        let platform = guess_platform(&root);
        push(root, platform);
    }

    // Game Pass: <drive>:\XboxGames\S.T.A.L.K.E.R. 2...\Content
    #[cfg(windows)]
    for letter in b'C'..=b'Z' {
        let xbox = PathBuf::from(format!("{}:\\XboxGames", letter as char));
        if let Ok(rd) = std::fs::read_dir(&xbox) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.contains("s.t.a.l.k.e.r. 2") || name.contains("stalker 2") {
                    push(e.path().join("Content"), Platform::GamePass);
                }
            }
        }
    }

    // GOG
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok(games) = hklm.open_subkey("SOFTWARE\\WOW6432Node\\GOG.com\\Games") {
            for name in games.enum_keys().flatten() {
                if let Ok(k) = games.open_subkey(&name) {
                    let title: String = k.get_value("gameName").unwrap_or_default();
                    if title.to_lowercase().contains("s.t.a.l.k.e.r. 2") {
                        let path: String = k.get_value("path").unwrap_or_default();
                        push(PathBuf::from(path), Platform::Gog);
                    }
                }
            }
        }
    }

    // Epic
    #[cfg(windows)]
    if let Ok(rd) = std::fs::read_dir("C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests") {
        for e in rd.flatten() {
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    let title = v["DisplayName"].as_str().unwrap_or("").to_lowercase();
                    if title.contains("s.t.a.l.k.e.r. 2") {
                        if let Some(loc) = v["InstallLocation"].as_str() {
                            push(PathBuf::from(loc), Platform::Epic);
                        }
                    }
                }
            }
        }
    }

    found
}

fn steam_libraries() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(p) = k.get_value::<String, _>("SteamPath") {
                roots.push(PathBuf::from(p.replace('/', "\\")));
            }
        }
    }
    #[cfg(windows)]
    roots.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/data/Steam", ".steam/root"] {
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

/// PIDs of the game's shipping executables. Empty when the game is not running.
#[cfg(windows)]
pub fn running_pids() -> Vec<u32> {
    let Ok(output) = hidden_command("tasklist").args(["/FO", "CSV", "/NH"]).output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .filter_map(|line| {
            let mut fields = line.trim_matches('"').split("\",\"");
            let image = fields.next()?.to_lowercase();
            if !SHIPPING_EXES.iter().any(|exe| image == exe.to_lowercase()) {
                return None;
            }
            fields.next()?.parse().ok()
        })
        .collect()
}

/// Under Proton the game shows up as a process whose command line names the exe.
#[cfg(not(windows))]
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

/// True while a process exists and is not a zombie. Linux reads /proc; Windows
/// falls back to tasklist.
#[cfg(not(windows))]
pub fn process_alive(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    let Some((_, rest)) = stat.rsplit_once(')') else { return false };
    !matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    hidden_command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")))
        .unwrap_or(false)
}

/// Tool processes are started in their own process group, so the group leader's
/// PID is also the group id.
#[cfg(unix)]
pub fn process_group_alive(pgid: u32) -> bool {
    hidden_command("kill")
        .args(["-0", "--", &format!("-{pgid}")])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub fn process_group_alive(pid: u32) -> bool {
    process_alive(pid)
}

#[cfg(unix)]
fn signal(args: &[&str]) {
    let _ = hidden_command("kill").args(args).stderr(std::process::Stdio::null()).status();
}

#[cfg(unix)]
fn signal_pid(pid: u32, signal_name: &str) {
    signal(&[signal_name, "--", &pid.to_string()]);
}

#[cfg(unix)]
fn signal_group(pgid: u32, signal_name: &str) {
    signal(&[signal_name, "--", &format!("-{pgid}")]);
}

#[cfg(unix)]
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
#[cfg(unix)]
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
            "Prozessgruppe {pid} konnte nicht beendet werden.",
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
        "Prozess {pid} konnte nicht beendet werden.",
        "Process {pid} could not be terminated.",
        "Процесс {pid} не удалось завершить.",
        pid = pid
    ));
}

#[cfg(windows)]
pub fn stop_process_tree(pid: u32, _group: bool) -> Result<()> {
    if !process_alive(pid) {
        return Ok(());
    }
    let status = hidden_command("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
    if status.map(|status| status.success()).unwrap_or(false) && !process_alive(pid) {
        Ok(())
    } else {
        bail!(tr!(
            "Prozess {pid} konnte nicht beendet werden.",
            "Process {pid} could not be terminated.",
            "Процесс {pid} не удалось завершить.",
            pid = pid
        ));
    }
}

/// Stops every game process found by `running_pids`.
pub fn stop_running() -> Result<()> {
    let pids = running_pids();
    if pids.is_empty() {
        return Ok(());
    }
    let mut first_error = None;
    for pid in pids {
        if let Err(error) = stop_process_tree(pid, false) {
            if first_error.is_none() {
                first_error = Some(error);
            }
        }
    }
    if !running_pids().is_empty() {
        return Err(first_error.unwrap_or_else(|| {
            anyhow!(tr!(
                "Stalker 2 läuft noch und konnte nicht beendet werden.",
                "Stalker 2 is still running and could not be stopped.",
                "Stalker 2 всё ещё работает, и его не удалось остановить."
            ))
        }));
    }
    Ok(())
}

/// Opens a URL with the system handler (used for steam:// links).
fn open_url(url: &str) -> Result<()> {
    crate::util::open_external(url)?;
    Ok(())
}

pub fn launch(game: &GameInfo, settings: &Settings) -> Result<()> {
    let use_steam = match settings.launch_method {
        LaunchMethod::Steam => true,
        LaunchMethod::Direct => false,
        LaunchMethod::Lutris => {
            if cfg!(windows) {
                bail!(tr!("Lutris ist nur unter Linux verfügbar.", "Lutris is only available on Linux.", "Lutris доступен только в Linux."));
            }
            let id = settings.lutris_id.ok_or_else(|| {
                anyhow!(tr!(
                    "Kein Lutris-Spiel ausgewählt. Wähle es in den Einstellungen unter „Spielstart“.",
                    "No Lutris game selected. Choose one in Settings under “Launch”.", "Игра Lutris не выбрана. Выберите её в настройках в разделе «Запуск»."
                ))
            })?;
            return crate::lutris::launch(id);
        }
        LaunchMethod::Auto => game.platform == Platform::Steam || !cfg!(windows),
    };
    if use_steam {
        let mut url = format!("steam://rungameid/{STEAM_APP_ID}");
        if !settings.launch_args.trim().is_empty() {
            url = format!("steam://run/{STEAM_APP_ID}//{}/", settings.launch_args.trim());
        }
        return open_url(&url);
    }
    let Some(exe) = &game.exe else {
        bail!(tr!("Keine Spiel-EXE gefunden. Bitte Startmethode „Steam“ wählen oder den Spielordner prüfen.", "No game executable found. Choose the “Steam” launch method or check the game folder.", "Исполняемый файл игры не найден. Выберите способ запуска «Steam» или проверьте папку игры."));
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(Path::new(exe).parent().unwrap_or(Path::new(".")));
    cmd.args(settings.launch_args.split_whitespace());
    cmd.spawn()?;
    Ok(())
}

#[cfg(all(test, unix))]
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
    fn stops_a_spawned_process_group() {
        let mut child = Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        assert!(process_group_alive(child.id()));
        stop_process_tree(child.id(), true).unwrap();
        let _ = child.wait();
        assert!(!process_alive(child.id()));
    }
}
