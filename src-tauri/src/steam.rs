//! Native Steam client detection, `config/loginusers.vdf`, launch planning and
//! download detection.
use crate::model::Platform;
use crate::tr;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const NATIVE_CLIENT_DIRS: [&str; 3] = [".steam/steam", ".local/share/Steam", ".steam/root"];
const FLATPAK_MARKER: &str = ".var/app/com.valvesoftware.Steam";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SteamClientState {
    NotFound,
    Stopped,
    RunningOffline,
    RunningOnline,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Native Steam client root for the current user. Flatpak Steam is not native
/// and is deliberately ignored here.
pub fn native_client_root() -> Option<PathBuf> {
    native_client_root_in(&home_dir()?)
}

/// Client installation and running state. A live process requires both
/// `~/.steam/steam.pid` and a `steam.pipe` descriptor in `/proc/<pid>/fd`.
pub fn client_state() -> SteamClientState {
    match home_dir() {
        Some(home) => client_state_in(&home, Path::new("/proc")),
        None => SteamClientState::NotFound,
    }
}

/// `WantsOfflineMode` of the active account in `config/loginusers.vdf`.
/// Missing native Steam, loginusers.vdf, active user or a malformed file gives
/// `None`; a missing key on the active account means online (`Some(false)`).
pub fn wants_offline() -> Option<bool> {
    wants_offline_at(&native_client_root()?)
}

/// Rewrites only the active account's `WantsOfflineMode`, adding the key when
/// missing. Steam must be stopped. The original file is backed up once to
/// `<S2MM data>/steam-backups/loginusers.vdf` before the atomic write; an
/// existing backup is preserved across later writes.
pub fn set_wants_offline(value: bool) -> Result<()> {
    let home = home_dir().ok_or_else(|| {
        anyhow!(tr!(
            "Home folder not found; cannot locate Steam.",
            "Домашняя папка не найдена; не удалось найти Steam."
        ))
    })?;
    set_wants_offline_in(
        &home,
        Path::new("/proc"),
        &crate::portable_data_dir(),
        value,
    )
}

fn native_client_root_in(home: &Path) -> Option<PathBuf> {
    NATIVE_CLIENT_DIRS
        .iter()
        .map(|rel| home.join(rel))
        .find(|root| !is_flatpak_path(root) && is_client_root(root))
}

fn is_flatpak_path(path: &Path) -> bool {
    if path.to_string_lossy().contains(FLATPAK_MARKER) {
        return true;
    }
    path.canonicalize()
        .map(|real| real.to_string_lossy().contains(FLATPAK_MARKER))
        .unwrap_or(false)
}

fn is_client_root(root: &Path) -> bool {
    root.join("steamapps/libraryfolders.vdf").is_file()
        || (root.join("steam.sh").is_file() && root.join("steamapps").is_dir())
}

fn client_state_in(home: &Path, proc_root: &Path) -> SteamClientState {
    let Some(root) = native_client_root_in(home) else {
        return SteamClientState::NotFound;
    };
    client_state_with_root(home, &root, proc_root)
}

fn client_state_with_root(home: &Path, root: &Path, proc_root: &Path) -> SteamClientState {
    if !steam_running_in(home, proc_root) {
        return SteamClientState::Stopped;
    }
    match wants_offline_at(root) {
        Some(true) => SteamClientState::RunningOffline,
        _ => SteamClientState::RunningOnline,
    }
}

fn steam_running_in(home: &Path, proc_root: &Path) -> bool {
    let Ok(pid_text) = std::fs::read_to_string(home.join(".steam/steam.pid")) else {
        return false;
    };
    let Ok(pid) = pid_text.trim().parse::<u32>() else {
        return false;
    };
    if pid == 0 || !process_alive_in(proc_root, pid) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(proc_root.join(pid.to_string()).join("fd")) else {
        return false;
    };
    entries.flatten().any(|entry| {
        std::fs::read_link(entry.path())
            .ok()
            .and_then(|target| target.file_name().map(|name| name.to_os_string()))
            .is_some_and(|name| name.as_os_str() == OsStr::new("steam.pipe"))
    })
}

fn process_alive_in(proc_root: &Path, pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(proc_root.join(pid.to_string()).join("stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    !matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Str,
    Open,
    Close,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    text: String,
    start: usize,
    end: usize,
}

#[derive(Debug, Clone)]
struct Entry {
    key: String,
    key_token: usize,
    value_token: Option<usize>,
    block: Option<Block>,
}

#[derive(Debug, Clone)]
struct Block {
    close_pos: usize,
    entries: Vec<Entry>,
}

struct ParsedVdf {
    tokens: Vec<Token>,
    root: Block,
}

fn invalid_vdf() -> anyhow::Error {
    anyhow!(tr!(
        "Steam loginusers.vdf is invalid.",
        "Файл loginusers.vdf повреждён."
    ))
}

fn parse_vdf(input: &str) -> Result<ParsedVdf> {
    let tokens = tokenize_vdf(input)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let root = parser.parse_entries(false, input.len())?;
    Ok(ParsedVdf { tokens, root })
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl Parser<'_> {
    fn parse_entries(&mut self, closed: bool, input_len: usize) -> Result<Block> {
        let mut entries = Vec::new();
        loop {
            let Some(token) = self.tokens.get(self.pos) else {
                if closed {
                    bail!(invalid_vdf());
                }
                return Ok(Block {
                    close_pos: input_len,
                    entries,
                });
            };
            match token.kind {
                TokenKind::Close => {
                    if !closed {
                        bail!(invalid_vdf());
                    }
                    let close_pos = token.start;
                    self.pos += 1;
                    return Ok(Block { close_pos, entries });
                }
                TokenKind::Open => bail!(invalid_vdf()),
                TokenKind::Str => {
                    let key_index = self.pos;
                    let key = token.text.clone();
                    self.pos += 1;
                    let Some(next) = self.tokens.get(self.pos) else {
                        bail!(invalid_vdf());
                    };
                    match next.kind {
                        TokenKind::Str => {
                            let value_token = self.pos;
                            self.pos += 1;
                            entries.push(Entry {
                                key,
                                key_token: key_index,
                                value_token: Some(value_token),
                                block: None,
                            });
                        }
                        TokenKind::Open => {
                            self.pos += 1;
                            let block = self.parse_entries(true, input_len)?;
                            entries.push(Entry {
                                key,
                                key_token: key_index,
                                value_token: None,
                                block: Some(block),
                            });
                        }
                        TokenKind::Close => bail!(invalid_vdf()),
                    }
                }
            }
        }
    }
}

fn tokenize_vdf(input: &str) -> Result<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = if input.starts_with('\u{feff}') { 3 } else { 0 };
    while i < bytes.len() {
        let byte = bytes[i];
        if byte.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if byte == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                let Some(end) = input[i + 2..].find("*/") else {
                    bail!(invalid_vdf());
                };
                i += 2 + end + 2;
                continue;
            }
        }
        match byte {
            b'{' => {
                tokens.push(Token {
                    kind: TokenKind::Open,
                    text: String::new(),
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
            b'}' => {
                tokens.push(Token {
                    kind: TokenKind::Close,
                    text: String::new(),
                    start: i,
                    end: i + 1,
                });
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut text = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    match bytes[i] {
                        b'"' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        b'\\' if i + 1 < bytes.len() => {
                            let escaped = bytes[i + 1];
                            match escaped {
                                b'n' => {
                                    text.push('\n');
                                    i += 2;
                                }
                                b't' => {
                                    text.push('\t');
                                    i += 2;
                                }
                                b'r' => {
                                    text.push('\r');
                                    i += 2;
                                }
                                b'"' => {
                                    text.push('"');
                                    i += 2;
                                }
                                b'\\' => {
                                    text.push('\\');
                                    i += 2;
                                }
                                _ => {
                                    let ch = input[i + 1..].chars().next().unwrap_or('\\');
                                    text.push('\\');
                                    text.push(ch);
                                    i += 1 + ch.len_utf8();
                                }
                            }
                        }
                        _ => {
                            let ch = input[i..].chars().next().unwrap();
                            text.push(ch);
                            i += ch.len_utf8();
                        }
                    }
                }
                if !closed {
                    bail!(invalid_vdf());
                }
                tokens.push(Token {
                    kind: TokenKind::Str,
                    text,
                    start,
                    end: i,
                });
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !bytes[i].is_ascii_whitespace()
                    && !matches!(bytes[i], b'{' | b'}' | b'"')
                {
                    i += 1;
                }
                if i == start {
                    bail!(invalid_vdf());
                }
                tokens.push(Token {
                    kind: TokenKind::Str,
                    text: input[start..i].to_string(),
                    start,
                    end: i,
                });
            }
        }
    }
    Ok(tokens)
}

fn value_for<'a>(block: &'a Block, tokens: &'a [Token], key: &str) -> Option<&'a str> {
    let entry = block
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key))?;
    let token = tokens.get(entry.value_token?)?;
    Some(token.text.as_str())
}

fn is_truthy(value: &str) -> bool {
    let value = value.trim();
    value == "1" || value.eq_ignore_ascii_case("true")
}

fn active_user<'a>(root: &'a Block, tokens: &[Token]) -> Option<(&'a str, &'a Block)> {
    let users = root
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("users"))?
        .block
        .as_ref()?;
    let mut best: Option<(&'a str, &'a Block, bool, u64)> = None;
    for entry in &users.entries {
        let Some(block) = entry.block.as_ref() else {
            continue;
        };
        let most_recent = value_for(block, tokens, "MostRecent")
            .map(is_truthy)
            .unwrap_or(false);
        let timestamp = value_for(block, tokens, "Timestamp")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let better = match best {
            None => true,
            Some((id, _, best_recent, best_timestamp)) => {
                (most_recent, timestamp, entry.key.as_str()) > (best_recent, best_timestamp, id)
            }
        };
        if better {
            best = Some((entry.key.as_str(), block, most_recent, timestamp));
        }
    }
    best.map(|(id, block, _, _)| (id, block))
}

fn wants_offline_at(root: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(root.join("config/loginusers.vdf")).ok()?;
    let parsed = parse_vdf(&text).ok()?;
    let (_, user) = active_user(&parsed.root, &parsed.tokens)?;
    Some(
        value_for(user, &parsed.tokens, "WantsOfflineMode")
            .map(is_truthy)
            .unwrap_or(false),
    )
}

fn rewrite_wants_offline(input: &str, value: bool) -> Result<String> {
    let parsed = parse_vdf(input)?;
    let (_, user) = active_user(&parsed.root, &parsed.tokens).ok_or_else(|| {
        anyhow!(tr!(
            "No active Steam account found.",
            "Активный аккаунт Steam не найден."
        ))
    })?;
    let bit = if value { "1" } else { "0" };
    if let Some(entry) = user
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("WantsOfflineMode"))
    {
        let Some(value_token) = entry.value_token else {
            bail!(invalid_vdf());
        };
        let token = &parsed.tokens[value_token];
        let mut output = String::with_capacity(input.len());
        output.push_str(&input[..token.start]);
        output.push('"');
        output.push_str(bit);
        output.push('"');
        output.push_str(&input[token.end..]);
        return Ok(output);
    }
    let newline = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let close_pos = user.close_pos;
    let line_start = input[..close_pos]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let close_line = &input[line_start..close_pos];

    let mut indent: Option<String> = None;
    let mut separator: Option<String> = None;
    for entry in &user.entries {
        let key_token = &parsed.tokens[entry.key_token];
        let entry_line_start = input[..key_token.start]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let prefix = &input[entry_line_start..key_token.start];
        if prefix.chars().all(|c| c == ' ' || c == '\t') {
            let candidate = prefix.to_string();
            if indent
                .as_ref()
                .map(|current| current.is_empty() && !candidate.is_empty())
                .unwrap_or(true)
            {
                indent = Some(candidate);
            }
        }
        if separator.is_none() {
            if let Some(value_token) = entry.value_token {
                let gap = &input[key_token.end..parsed.tokens[value_token].start];
                if !gap.is_empty()
                    && !gap.contains('\n')
                    && gap.chars().all(|c| c == ' ' || c == '\t')
                {
                    separator = Some(gap.to_string());
                }
            }
        }
    }
    let separator = separator.unwrap_or_else(|| "\t\t".into());
    let multiline_close = close_line.chars().all(|c| c == ' ' || c == '\t');
    if multiline_close {
        let indent = indent.unwrap_or_else(|| format!("{close_line}\t"));
        let insertion = format!("{indent}\"WantsOfflineMode\"{separator}\"{bit}\"{newline}");
        let mut output = String::with_capacity(input.len() + insertion.len());
        output.push_str(&input[..line_start]);
        output.push_str(&insertion);
        output.push_str(&input[line_start..]);
        Ok(output)
    } else {
        let insertion = format!(" \"WantsOfflineMode\"{separator}\"{bit}\"");
        let mut output = String::with_capacity(input.len() + insertion.len());
        output.push_str(&input[..close_pos]);
        output.push_str(&insertion);
        output.push_str(&input[close_pos..]);
        Ok(output)
    }
}

fn set_wants_offline_in(home: &Path, proc_root: &Path, data_dir: &Path, value: bool) -> Result<()> {
    let root = native_client_root_in(home).ok_or_else(|| {
        anyhow!(tr!(
            "Native Steam client not found.",
            "Нативный клиент Steam не найден."
        ))
    })?;
    match client_state_with_root(home, &root, proc_root) {
        SteamClientState::RunningOffline | SteamClientState::RunningOnline => {
            bail!(tr!(
                "Close Steam before changing the offline mode.",
                "Закройте Steam перед изменением офлайн-режима."
            ));
        }
        SteamClientState::Stopped => {}
        SteamClientState::NotFound => unreachable!("native client root was found"),
    }
    let config_path = root.join("config/loginusers.vdf");
    let original = std::fs::read_to_string(&config_path)
        .with_context(|| tr!("Reading {}", "Чтение {}", config_path.display()))?;
    let updated = rewrite_wants_offline(&original, value)?;
    let permissions = std::fs::metadata(&config_path)
        .ok()
        .map(|meta| meta.permissions());
    let backup_path = data_dir.join("steam-backups/loginusers.vdf");
    if !backup_path.exists() {
        crate::util::write_bytes(&backup_path, original.as_bytes())?;
    }
    crate::util::write_bytes(&config_path, updated.as_bytes())?;
    if let Some(permissions) = permissions {
        let _ = std::fs::set_permissions(&config_path, permissions);
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SteamLaunchChoice {
    Auto,
    RestartOffline,
    ContinueOnline,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SteamDownloadState {
    Downloading,
    Queued,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamDownload {
    pub app_id: u32,
    pub name: String,
    pub state: SteamDownloadState,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamLaunchCheck {
    pub client: SteamClientState,
    pub downloads: Vec<SteamDownload>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SteamRunRestore {
    pub managed: bool,
    pub original_wants_offline: Option<bool>,
    pub was_running_before: bool,
    pub minimized: bool,
}

impl SteamRunRestore {
    pub fn unmanaged() -> Self {
        Self::default()
    }
}

trait SteamRuntime {
    fn client_state(&self) -> SteamClientState;
    fn wants_offline(&self) -> Option<bool>;
    fn set_wants_offline(&self, value: bool) -> Result<()>;
    fn start_client(&self, minimized: bool) -> Result<()>;
    fn shutdown_client(&self) -> Result<()>;
    fn wait_timeout(&self) -> Duration {
        Duration::from_secs(60)
    }
}

pub fn launch_check() -> SteamLaunchCheck {
    match home_dir() {
        Some(home) => launch_check_in(&home, Path::new("/proc")),
        None => SteamLaunchCheck {
            client: SteamClientState::NotFound,
            downloads: Vec::new(),
        },
    }
}

fn launch_check_in(home: &Path, proc_root: &Path) -> SteamLaunchCheck {
    let client = client_state_in(home, proc_root);
    let downloads = if matches!(
        client,
        SteamClientState::RunningOnline | SteamClientState::RunningOffline
    ) {
        native_client_root_in(home)
            .map(|root| detect_downloads_in(&root))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    SteamLaunchCheck { client, downloads }
}

const STATE_UPDATE_REQUIRED: u64 = 1 << 1;
const STATE_UPDATE_QUEUED: u64 = 1 << 3;
const STATE_UPDATE_RUNNING: u64 = 1 << 8;
const STATE_UPDATE_PAUSED: u64 = 1 << 9;
const STATE_UPDATE_STARTED: u64 = 1 << 10;
const STATE_UPDATE_STAGING: u64 = 1 << 12;
const STATE_UPDATE_VALIDATING: u64 = 1 << 13;

#[derive(Clone, Debug)]
struct AppManifest {
    app_id: u32,
    name: String,
    flags: u64,
    downloaded_bytes: u64,
    total_bytes: u64,
}

fn collect_vdf_paths(block: &Block, tokens: &[Token], out: &mut Vec<PathBuf>) {
    for entry in &block.entries {
        if let Some(value_token) = entry.value_token {
            if entry.key.eq_ignore_ascii_case("path") {
                if let Some(token) = tokens.get(value_token) {
                    let value = token.text.trim();
                    if !value.is_empty() {
                        out.push(PathBuf::from(value));
                    }
                }
            }
        }
        if let Some(child) = &entry.block {
            collect_vdf_paths(child, tokens, out);
        }
    }
}

fn library_roots(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    let libraryfolders = root.join("steamapps/libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(libraryfolders) {
        if let Ok(parsed) = parse_vdf(&text) {
            let mut paths = Vec::new();
            collect_vdf_paths(&parsed.root, &parsed.tokens, &mut paths);
            roots.extend(paths);
        }
    }
    let mut seen = BTreeSet::new();
    roots.retain(|path| seen.insert(path.clone()));
    roots
}

fn manifest_id_from_name(name: &str) -> Option<u32> {
    name.strip_prefix("appmanifest_")?
        .strip_suffix(".acf")?
        .parse()
        .ok()
}

fn parse_manifest_int(value: &str) -> Option<u64> {
    let value = value.trim();
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()
    } else {
        value.parse().ok()
    }
}

fn parse_appmanifest(path: &Path, fallback_id: u32) -> Option<AppManifest> {
    let text = std::fs::read_to_string(path).ok()?;
    let parsed = parse_vdf(&text).ok()?;
    let app_state = parsed
        .root
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("AppState"))
        .and_then(|entry| entry.block.as_ref())
        .unwrap_or(&parsed.root);
    let app_id = value_for(app_state, &parsed.tokens, "appid")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(fallback_id);
    let name = value_for(app_state, &parsed.tokens, "name")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("App {app_id}"));
    let flags = value_for(app_state, &parsed.tokens, "StateFlags")
        .and_then(parse_manifest_int)
        .unwrap_or(0);
    let downloaded_bytes = value_for(app_state, &parsed.tokens, "BytesDownloaded")
        .and_then(parse_manifest_int)
        .unwrap_or(0);
    let total_bytes = value_for(app_state, &parsed.tokens, "BytesToDownload")
        .and_then(parse_manifest_int)
        .unwrap_or(0);
    Some(AppManifest {
        app_id,
        name,
        flags,
        downloaded_bytes,
        total_bytes,
    })
}

fn collect_manifests(roots: &[PathBuf]) -> BTreeMap<u32, AppManifest> {
    let mut manifests = BTreeMap::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root.join("steamapps")) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            let Some(fallback_id) = manifest_id_from_name(name) else {
                continue;
            };
            if let Some(manifest) = parse_appmanifest(&path, fallback_id) {
                manifests.entry(manifest.app_id).or_insert(manifest);
            }
        }
    }
    manifests
}

fn manifest_download_state(flags: u64) -> Option<SteamDownloadState> {
    let active = flags & (STATE_UPDATE_RUNNING | STATE_UPDATE_STAGING | STATE_UPDATE_VALIDATING);
    if flags & STATE_UPDATE_PAUSED != 0 && active == 0 {
        return None;
    }
    if active != 0 || flags & STATE_UPDATE_STARTED != 0 {
        return Some(SteamDownloadState::Downloading);
    }
    if flags & (STATE_UPDATE_QUEUED | STATE_UPDATE_REQUIRED) != 0 {
        return Some(SteamDownloadState::Queued);
    }
    None
}

fn downloading_app_ids(root: &Path) -> BTreeSet<u32> {
    let Ok(entries) = std::fs::read_dir(root.join("steamapps/downloading")) else {
        return BTreeSet::new();
    };
    let mut ids = BTreeSet::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(app_id) = name.parse::<u32>() else {
            continue;
        };
        let path = entry.path();
        let non_empty = match std::fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => std::fs::read_dir(&path)
                .map(|mut entries| entries.next().is_some())
                .unwrap_or(false),
            Ok(meta) if meta.is_file() => meta.len() > 0,
            _ => false,
        };
        if non_empty {
            ids.insert(app_id);
        }
    }
    ids
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LogDownloadState {
    Active,
    Queued,
    Paused,
    Idle,
}

fn classify_log_state(text: &str) -> Option<LogDownloadState> {
    let text = text.to_ascii_lowercase();
    if text.contains("paused") {
        return Some(LogDownloadState::Paused);
    }
    if text.contains("queued") || text.contains("update required") {
        return Some(LogDownloadState::Queued);
    }
    if text.contains("running")
        || text.contains("downloading")
        || text.contains("started")
        || text.contains("staging")
        || text.contains("validating")
    {
        return Some(LogDownloadState::Active);
    }
    if text.contains("fully installed")
        || text.contains("completed")
        || text.contains("none")
        || text.contains("idle")
    {
        return Some(LogDownloadState::Idle);
    }
    None
}

fn parse_appid_marker(lower: &str, marker: &str) -> Option<u32> {
    let index = lower.find(marker)?;
    let rest = &lower[index + marker.len()..];
    let rest = rest.trim_start_matches([':', ' ', '\t']);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

fn parse_content_log_line(line: &str) -> Option<(u32, LogDownloadState)> {
    let lower = line.to_ascii_lowercase();
    let app_id = parse_appid_marker(&lower, "appid")
        .or_else(|| parse_appid_marker(&lower, "downloading item"))?;
    if let Some((_, after)) = lower.split_once("->") {
        return classify_log_state(after.trim()).map(|state| (app_id, state));
    }
    if lower.contains("downloading item") {
        return Some((app_id, LogDownloadState::Active));
    }
    classify_log_state(&lower).map(|state| (app_id, state))
}

fn parse_content_log(root: &Path) -> BTreeMap<u32, LogDownloadState> {
    let Ok(text) = std::fs::read_to_string(root.join("logs/content_log.txt")) else {
        return BTreeMap::new();
    };
    let mut latest = BTreeMap::new();
    for line in text.lines() {
        if let Some((app_id, state)) = parse_content_log_line(line) {
            latest.insert(app_id, state);
        }
    }
    latest
}

fn detect_downloads_in(root: &Path) -> Vec<SteamDownload> {
    let roots = library_roots(root);
    let manifests = collect_manifests(&roots);
    let mut states: BTreeMap<u32, SteamDownloadState> = BTreeMap::new();
    let mut paused_manifests: BTreeSet<u32> = BTreeSet::new();
    for (app_id, manifest) in &manifests {
        let active = manifest.flags
            & (STATE_UPDATE_RUNNING | STATE_UPDATE_STAGING | STATE_UPDATE_VALIDATING);
        if manifest.flags & STATE_UPDATE_PAUSED != 0 && active == 0 {
            paused_manifests.insert(*app_id);
            continue;
        }
        if let Some(state) = manifest_download_state(manifest.flags) {
            states.insert(*app_id, state);
        }
    }
    for library in &roots {
        for app_id in downloading_app_ids(library) {
            if paused_manifests.contains(&app_id) {
                continue;
            }
            states
                .entry(app_id)
                .or_insert(SteamDownloadState::Downloading);
        }
    }
    for (app_id, state) in parse_content_log(root) {
        match state {
            LogDownloadState::Idle | LogDownloadState::Paused => {
                states.remove(&app_id);
            }
            LogDownloadState::Active => {
                if !paused_manifests.contains(&app_id) {
                    states.insert(app_id, SteamDownloadState::Downloading);
                }
            }
            LogDownloadState::Queued => {
                if !paused_manifests.contains(&app_id) {
                    states.insert(app_id, SteamDownloadState::Queued);
                }
            }
        }
    }
    states
        .into_iter()
        .map(|(app_id, state)| {
            let (name, downloaded_bytes, total_bytes) = match manifests.get(&app_id) {
                Some(manifest) => (
                    manifest.name.clone(),
                    manifest.downloaded_bytes,
                    manifest.total_bytes,
                ),
                None => (format!("App {app_id}"), 0, 0),
            };
            SteamDownload {
                app_id,
                name,
                state,
                downloaded_bytes,
                total_bytes,
            }
        })
        .collect()
}

pub fn prepare_launch(
    platform: Platform,
    auto_start_offline: bool,
    start_minimized: bool,
    choice: Option<SteamLaunchChoice>,
) -> Result<SteamRunRestore> {
    prepare_launch_with(
        &NativeSteamRuntime,
        platform,
        auto_start_offline,
        start_minimized,
        choice,
    )
}

fn prepare_launch_with(
    runtime: &dyn SteamRuntime,
    platform: Platform,
    auto_start_offline: bool,
    start_minimized: bool,
    choice: Option<SteamLaunchChoice>,
) -> Result<SteamRunRestore> {
    if platform != Platform::Steam || !auto_start_offline {
        return Ok(SteamRunRestore::unmanaged());
    }
    let state = runtime.client_state();
    let choice = choice.unwrap_or(SteamLaunchChoice::Auto);
    match (state, choice) {
        (SteamClientState::NotFound, _)
        | (SteamClientState::RunningOffline, _)
        | (_, SteamLaunchChoice::ContinueOnline) => Ok(SteamRunRestore::unmanaged()),
        (SteamClientState::Stopped, SteamLaunchChoice::Auto)
        | (SteamClientState::Stopped, SteamLaunchChoice::RestartOffline) => {
            start_stopped_steam_offline(runtime, start_minimized)
        }
        (SteamClientState::RunningOnline, SteamLaunchChoice::Auto) => {
            bail!(tr!(
                "Steam is running online. Close Steam to let S2MM start it offline, or disable Steam auto offline mode.",
                "Steam запущен в обычном режиме. Закройте Steam, чтобы S2MM запустил его в офлайн-режиме, или отключите автозапуск Steam в офлайн-режиме."
            ))
        }
        (SteamClientState::RunningOnline, SteamLaunchChoice::RestartOffline) => {
            restart_steam_offline(runtime, start_minimized)
        }
    }
}

fn start_stopped_steam_offline(
    runtime: &dyn SteamRuntime,
    minimized: bool,
) -> Result<SteamRunRestore> {
    let original = runtime.wants_offline().ok_or_else(|| {
        anyhow!(tr!(
            "Could not read the current Steam offline mode.",
            "Не удалось определить текущий офлайн-режим Steam."
        ))
    })?;
    let record = SteamRunRestore {
        managed: true,
        original_wants_offline: Some(original),
        was_running_before: false,
        minimized,
    };
    let mut config_changed = false;
    let result = (|| -> Result<()> {
        runtime.set_wants_offline(true).context(tr!(
            "Could not prepare Steam offline mode.",
            "Не удалось подготовить офлайн-режим Steam."
        ))?;
        config_changed = true;
        runtime
            .start_client(minimized)
            .context(tr!("Could not start Steam.", "Не удалось запустить Steam."))?;
        if !wait_for_mode(runtime, WaitTarget::Offline) {
            bail!(tr!(
                "Steam did not start in offline mode in time.",
                "Steam не запустился в офлайн-режиме вовремя."
            ));
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(record),
        Err(error) => Err(rollback_error(runtime, &record, config_changed, error)),
    }
}

fn restart_steam_offline(runtime: &dyn SteamRuntime, minimized: bool) -> Result<SteamRunRestore> {
    let original = runtime.wants_offline().ok_or_else(|| {
        anyhow!(tr!(
            "Could not read the current Steam offline mode.",
            "Не удалось определить текущий офлайн-режим Steam."
        ))
    })?;
    let record = SteamRunRestore {
        managed: true,
        original_wants_offline: Some(original),
        was_running_before: true,
        minimized,
    };
    let mut config_changed = false;
    let result = (|| -> Result<()> {
        runtime
            .shutdown_client()
            .context(tr!("Could not stop Steam.", "Не удалось закрыть Steam."))?;
        if !wait_for_mode(runtime, WaitTarget::Stopped) {
            bail!(tr!(
                "Steam did not stop in time.",
                "Steam не закрылся вовремя."
            ));
        }
        runtime.set_wants_offline(true).context(tr!(
            "Could not prepare Steam offline mode.",
            "Не удалось подготовить офлайн-режим Steam."
        ))?;
        config_changed = true;
        runtime
            .start_client(minimized)
            .context(tr!("Could not start Steam.", "Не удалось запустить Steam."))?;
        if !wait_for_mode(runtime, WaitTarget::Offline) {
            bail!(tr!(
                "Steam did not start in offline mode in time.",
                "Steam не запустился в офлайн-режиме вовремя."
            ));
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(record),
        Err(error) => Err(rollback_error(runtime, &record, config_changed, error)),
    }
}

fn rollback_error(
    runtime: &dyn SteamRuntime,
    record: &SteamRunRestore,
    config_changed: bool,
    error: anyhow::Error,
) -> anyhow::Error {
    match restore_internal(runtime, record, config_changed) {
        Ok(()) => error,
        Err(rollback) => error.context(tr!(
            "Steam rollback also failed: {rollback:#}",
            "Не удалось откатить изменения Steam: {rollback:#}",
            rollback = rollback
        )),
    }
}

pub fn restore_after_game(record: &SteamRunRestore) -> Result<()> {
    restore_after_game_with(record, &NativeSteamRuntime)
}

fn restore_after_game_with(record: &SteamRunRestore, runtime: &dyn SteamRuntime) -> Result<()> {
    if !record.managed {
        return Ok(());
    }
    restore_internal(runtime, record, true)
}

fn restore_internal(
    runtime: &dyn SteamRuntime,
    record: &SteamRunRestore,
    config_changed: bool,
) -> Result<()> {
    if !record.managed {
        return Ok(());
    }
    if !config_changed && !record.was_running_before {
        // S2MM neither edited the preference nor started Steam (for example
        // the preference write failed because Steam started concurrently).
        // Leave the user's client alone.
        return Ok(());
    }
    let original = record.original_wants_offline.unwrap_or(false);
    let current = runtime.client_state();
    if matches!(
        current,
        SteamClientState::RunningOnline | SteamClientState::RunningOffline
    ) {
        let running_matches_original = match original {
            true => current == SteamClientState::RunningOffline,
            false => current == SteamClientState::RunningOnline,
        };
        if record.was_running_before && !config_changed && running_matches_original {
            return Ok(());
        }
        runtime
            .shutdown_client()
            .context(tr!("Could not stop Steam.", "Не удалось закрыть Steam."))?;
        if !wait_for_mode(runtime, WaitTarget::Stopped) {
            bail!(tr!(
                "Steam did not stop in time.",
                "Steam не закрылся вовремя."
            ));
        }
    }
    if config_changed {
        runtime.set_wants_offline(original).context(tr!(
            "Could not restore Steam offline mode.",
            "Не удалось восстановить офлайн-режим Steam."
        ))?;
    }
    if record.was_running_before {
        runtime
            .start_client(record.minimized)
            .context(tr!("Could not start Steam.", "Не удалось запустить Steam."))?;
        let target = if original {
            WaitTarget::Offline
        } else {
            WaitTarget::Online
        };
        if !wait_for_mode(runtime, target) {
            bail!(tr!(
                "Steam did not restart in time.",
                "Steam не перезапустился вовремя."
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum WaitTarget {
    Stopped,
    Offline,
    Online,
}

enum WaitProbe {
    Ready,
    Failed,
    Pending,
}

fn wait_for_mode(runtime: &dyn SteamRuntime, target: WaitTarget) -> bool {
    let timeout = runtime.wait_timeout();
    let start = Instant::now();
    loop {
        let probe = match (target, runtime.client_state()) {
            (WaitTarget::Stopped, SteamClientState::Stopped) => WaitProbe::Ready,
            (WaitTarget::Stopped, _) => WaitProbe::Pending,
            (WaitTarget::Offline, SteamClientState::RunningOffline) => WaitProbe::Ready,
            (WaitTarget::Offline, SteamClientState::RunningOnline) => WaitProbe::Failed,
            (WaitTarget::Offline, _) => WaitProbe::Pending,
            (WaitTarget::Online, SteamClientState::RunningOnline) => WaitProbe::Ready,
            (WaitTarget::Online, SteamClientState::RunningOffline) => WaitProbe::Failed,
            (WaitTarget::Online, _) => WaitProbe::Pending,
        };
        match probe {
            WaitProbe::Ready => return true,
            WaitProbe::Failed => return false,
            WaitProbe::Pending => {}
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return false;
        }
        std::thread::sleep((timeout - elapsed).min(Duration::from_millis(200)));
    }
}

fn steam_script() -> Result<PathBuf> {
    let root = native_client_root().ok_or_else(|| {
        anyhow!(tr!(
            "Native Steam client not found.",
            "Нативный клиент Steam не найден."
        ))
    })?;
    let script = root.join("steam.sh");
    if script.is_file() {
        return Ok(script);
    }
    if let Some(home) = home_dir() {
        let fallback = home.join(".steam/steam.sh");
        if fallback.is_file() {
            return Ok(fallback);
        }
    }
    bail!(tr!(
        "Steam launch script was not found at {path}.",
        "Скрипт запуска Steam не найден: {path}.",
        path = script.display()
    ))
}

fn start_command(script: &Path, minimized: bool) -> std::process::Command {
    let mut command = crate::util::external_command(script);
    if minimized {
        command.arg("-silent");
    }
    command
}

fn shutdown_command(script: &Path) -> std::process::Command {
    let mut command = crate::util::external_command(script);
    command.arg("-shutdown");
    command
}

fn spawn_detached(mut command: std::process::Command, error_message: String) -> Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn().with_context(|| error_message)?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn start_steam(minimized: bool) -> Result<()> {
    let script = steam_script()?;
    spawn_detached(
        start_command(&script, minimized),
        tr!("Could not start Steam.", "Не удалось запустить Steam."),
    )
}

fn shutdown_steam() -> Result<()> {
    let script = steam_script()?;
    spawn_detached(
        shutdown_command(&script),
        tr!("Could not stop Steam.", "Не удалось закрыть Steam."),
    )
}

struct NativeSteamRuntime;

impl SteamRuntime for NativeSteamRuntime {
    fn client_state(&self) -> SteamClientState {
        client_state()
    }

    fn wants_offline(&self) -> Option<bool> {
        wants_offline()
    }

    fn set_wants_offline(&self, value: bool) -> Result<()> {
        set_wants_offline(value)
    }

    fn start_client(&self, minimized: bool) -> Result<()> {
        start_steam(minimized)
    }

    fn shutdown_client(&self) -> Result<()> {
        shutdown_steam()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    const LOGINUSERS: &str = "\"users\"\n{\n\t\"111\"\n\t{\n\t\t\"AccountName\"\t\t\"alpha\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t\t\"Timestamp\"\t\t\"200\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n\t\"222\"\n\t{\n\t\t\"AccountName\"\t\t\"beta\"\n\t\t// keep this comment\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t}\n}\n";
    const LOGINUSERS_OFFLINE: &str = "\"users\"\n{\n\t\"111\"\n\t{\n\t\t\"AccountName\"\t\t\"alpha\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t\t\"Timestamp\"\t\t\"200\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n\t\"222\"\n\t{\n\t\t\"AccountName\"\t\t\"beta\"\n\t\t// keep this comment\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n}\n";

    fn temp_dir(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("s2mm-steam-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn create_client_at(root: &Path) {
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            "\"libraryfolders\"\n{\n}\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
    }

    fn make_client(home: &Path) -> PathBuf {
        let root = home.join(".local/share/Steam");
        create_client_at(&root);
        root
    }

    fn write_loginusers(root: &Path, content: &str) {
        std::fs::write(root.join("config/loginusers.vdf"), content).unwrap();
    }

    fn fake_running_steam(home: &Path, proc_root: &Path, pid: u32, pipe: &Path) {
        let pid_dir = proc_root.join(pid.to_string());
        std::fs::create_dir_all(pid_dir.join("fd")).unwrap();
        std::fs::write(pid_dir.join("stat"), format!("{pid} (steam) S 1 2 3\n")).unwrap();
        symlink(pipe, pid_dir.join("fd/9")).unwrap();
        std::fs::create_dir_all(home.join(".steam")).unwrap();
        std::fs::write(home.join(".steam/steam.pid"), pid.to_string()).unwrap();
    }

    #[test]
    fn client_state_serializes_camel_case() {
        for (state, name) in [
            (SteamClientState::NotFound, "notFound"),
            (SteamClientState::Stopped, "stopped"),
            (SteamClientState::RunningOffline, "runningOffline"),
            (SteamClientState::RunningOnline, "runningOnline"),
        ] {
            assert_eq!(
                serde_json::to_string(&state).unwrap(),
                format!("\"{name}\"")
            );
        }
    }

    #[test]
    fn native_client_root_ignores_incomplete_and_flatpak_roots() {
        let home = temp_dir("roots");
        assert_eq!(native_client_root_in(&home), None);

        let flatpak = home.join(".var/app/com.valvesoftware.Steam/data/Steam");
        create_client_at(&flatpak);
        assert_eq!(native_client_root_in(&home), None);

        std::fs::create_dir_all(home.join(".steam")).unwrap();
        symlink(&flatpak, home.join(".steam/steam")).unwrap();
        assert_eq!(native_client_root_in(&home), None);

        let native = home.join(".local/share/Steam");
        create_client_at(&native);
        assert_eq!(native_client_root_in(&home), Some(native));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn native_client_root_prefers_steam_symlink_when_present() {
        let home = temp_dir("roots-link");
        let native = make_client(&home);
        std::fs::create_dir_all(home.join(".steam")).unwrap();
        symlink(&native, home.join(".steam/steam")).unwrap();
        assert_eq!(
            native_client_root_in(&home),
            Some(home.join(".steam/steam"))
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn client_state_reports_stopped_when_pid_is_missing_stale_or_not_steam() {
        let home = temp_dir("stopped");
        let root = make_client(&home);
        write_loginusers(&root, LOGINUSERS);
        let proc_root = temp_dir("proc-stopped");
        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::Stopped
        );

        std::fs::create_dir_all(home.join(".steam")).unwrap();
        std::fs::write(home.join(".steam/steam.pid"), "4242\n").unwrap();
        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::Stopped
        );

        let pid_dir = proc_root.join("4242");
        std::fs::create_dir_all(pid_dir.join("fd")).unwrap();
        std::fs::write(pid_dir.join("stat"), "4242 (steam) S 1 2 3\n").unwrap();
        symlink("/tmp/not-a-steam-pipe", pid_dir.join("fd/3")).unwrap();
        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::Stopped
        );

        std::fs::write(pid_dir.join("stat"), "4242 (steam) Z 1 2 3\n").unwrap();
        std::fs::remove_file(pid_dir.join("fd/3")).unwrap();
        symlink(root.join("steam.pipe"), pid_dir.join("fd/3")).unwrap();
        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::Stopped
        );

        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    #[test]
    fn client_state_reports_running_online_or_offline_from_active_user() {
        let home = temp_dir("running");
        let root = make_client(&home);
        write_loginusers(&root, LOGINUSERS);
        let proc_root = temp_dir("proc-running");
        fake_running_steam(&home, &proc_root, 777, &root.join("steam.pipe"));

        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::RunningOnline
        );
        write_loginusers(&root, LOGINUSERS_OFFLINE);
        assert_eq!(
            client_state_in(&home, &proc_root),
            SteamClientState::RunningOffline
        );

        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    #[test]
    fn wants_offline_uses_most_recent_account_and_missing_key_means_online() {
        let home = temp_dir("wants");
        let root = make_client(&home);
        assert_eq!(wants_offline_at(&root), None);

        write_loginusers(&root, LOGINUSERS);
        assert_eq!(wants_offline_at(&root), Some(false));

        let no_mode = "\"users\"\n{\n\t\"222\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t}\n}\n";
        write_loginusers(&root, no_mode);
        assert_eq!(wants_offline_at(&root), Some(false));

        let malformed = "\"users\"\n{\n\t\"222\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n";
        write_loginusers(&root, malformed);
        assert_eq!(wants_offline_at(&root), None);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn wants_offline_breaks_ties_by_timestamp_then_steam_id() {
        let home = temp_dir("wants-ties");
        let root = make_client(&home);

        let newest_timestamp = "\"users\"\n{\n\t\"999\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"50\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n\t\"888\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t}\n}\n";
        write_loginusers(&root, newest_timestamp);
        assert_eq!(wants_offline_at(&root), Some(false));

        let equal_timestamp = "\"users\"\n{\n\t\"999\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n\t\"888\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t}\n}\n";
        write_loginusers(&root, equal_timestamp);
        assert_eq!(wants_offline_at(&root), Some(true));

        let no_recent = "\"users\"\n{\n\t\"111\"\n\t{\n\t\t\"Timestamp\"\t\t\"10\"\n\t\t\"WantsOfflineMode\"\t\t\"1\"\n\t}\n\t\"222\"\n\t{\n\t\t\"Timestamp\"\t\t\"20\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t}\n}\n";
        write_loginusers(&root, no_recent);
        assert_eq!(wants_offline_at(&root), Some(false));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn set_wants_offline_rewrites_only_active_user_and_preserves_first_backup() {
        let home = temp_dir("set");
        let root = make_client(&home);
        write_loginusers(&root, LOGINUSERS);
        let data = temp_dir("set-data");
        let proc_root = temp_dir("set-proc");

        set_wants_offline_in(&home, &proc_root, &data, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            LOGINUSERS_OFFLINE
        );
        assert_eq!(
            std::fs::read_to_string(data.join("steam-backups/loginusers.vdf")).unwrap(),
            LOGINUSERS
        );
        assert_eq!(wants_offline_at(&root), Some(true));

        set_wants_offline_in(&home, &proc_root, &data, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            LOGINUSERS
        );
        assert_eq!(
            std::fs::read_to_string(data.join("steam-backups/loginusers.vdf")).unwrap(),
            LOGINUSERS,
            "the original user backup must not be replaced by S2MM's temporary offline edit"
        );
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(data).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    #[test]
    fn set_wants_offline_adds_missing_key_and_preserves_crlf() {
        let home = temp_dir("set-add");
        let root = make_client(&home);
        let original = "\"users\"\r\n{\r\n\t\"111\"\r\n\t{\r\n\t\t\"MostRecent\"\t\t\"1\"\r\n\t\t\"Timestamp\"\t\t\"50\"\r\n\t\t\"AccountName\"\t\t\"active\"\r\n\t}\r\n\t\"222\"\r\n\t{\r\n\t\t\"MostRecent\"\t\t\"0\"\r\n\t\t\"WantsOfflineMode\"\t\t\"1\"\r\n\t}\r\n}\r\n";
        let expected = "\"users\"\r\n{\r\n\t\"111\"\r\n\t{\r\n\t\t\"MostRecent\"\t\t\"1\"\r\n\t\t\"Timestamp\"\t\t\"50\"\r\n\t\t\"AccountName\"\t\t\"active\"\r\n\t\t\"WantsOfflineMode\"\t\t\"1\"\r\n\t}\r\n\t\"222\"\r\n\t{\r\n\t\t\"MostRecent\"\t\t\"0\"\r\n\t\t\"WantsOfflineMode\"\t\t\"1\"\r\n\t}\r\n}\r\n";
        write_loginusers(&root, original);
        let data = temp_dir("set-add-data");
        let proc_root = temp_dir("set-add-proc");

        set_wants_offline_in(&home, &proc_root, &data, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            expected
        );
        assert_eq!(wants_offline_at(&root), Some(true));
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(data).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    #[test]
    fn set_wants_offline_requires_stopped_native_client() {
        let home = temp_dir("set-refuse");
        let data = temp_dir("set-refuse-data");
        let proc_root = temp_dir("set-refuse-proc");
        assert!(set_wants_offline_in(&home, &proc_root, &data, true).is_err());

        let root = make_client(&home);
        write_loginusers(&root, LOGINUSERS);
        fake_running_steam(&home, &proc_root, 55, &root.join("steam.pipe"));
        assert!(set_wants_offline_in(&home, &proc_root, &data, false).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            LOGINUSERS
        );
        assert!(!data.join("steam-backups/loginusers.vdf").exists());

        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(data).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    #[test]
    fn set_wants_offline_rejects_unusable_loginusers_without_changes() {
        let home = temp_dir("set-bad");
        let root = make_client(&home);
        let data = temp_dir("set-bad-data");
        let proc_root = temp_dir("set-bad-proc");
        let malformed = "\"users\"\n{\n\t\"222\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n";
        write_loginusers(&root, malformed);

        assert!(set_wants_offline_in(&home, &proc_root, &data, true).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            malformed
        );
        assert!(!data.join("steam-backups/loginusers.vdf").exists());

        let no_users = "\"users\"\n{\n}\n";
        write_loginusers(&root, no_users);
        assert!(set_wants_offline_in(&home, &proc_root, &data, true).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("config/loginusers.vdf")).unwrap(),
            no_users
        );
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(data).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
    }

    use crate::model::Platform;
    use std::cell::{Cell, RefCell};

    struct FakeSteam {
        state: RefCell<SteamClientState>,
        wants: RefCell<Option<bool>>,
        calls: RefCell<Vec<String>>,
        fail_start: Cell<u8>,
        fail_shutdown: Cell<u8>,
        fail_set: Cell<u8>,
        shutdown_noop: Cell<bool>,
        start_noop: Cell<bool>,
        start_before_set: Cell<bool>,
        start_override: RefCell<Option<SteamClientState>>,
        wait_timeout: Cell<Duration>,
    }

    impl FakeSteam {
        fn new(state: SteamClientState, wants: Option<bool>) -> Self {
            Self {
                state: RefCell::new(state),
                wants: RefCell::new(wants),
                calls: RefCell::new(Vec::new()),
                fail_start: Cell::new(0),
                fail_shutdown: Cell::new(0),
                fail_set: Cell::new(0),
                shutdown_noop: Cell::new(false),
                start_noop: Cell::new(false),
                start_before_set: Cell::new(false),
                start_override: RefCell::new(None),
                wait_timeout: Cell::new(Duration::from_millis(10)),
            }
        }

        fn fail_next_start(&self) {
            self.fail_start.set(self.fail_start.get() + 1);
        }

        fn fail_next_shutdown(&self) {
            self.fail_shutdown.set(self.fail_shutdown.get() + 1);
        }

        fn fail_next_set(&self) {
            self.fail_set.set(self.fail_set.get() + 1);
        }

        fn state(&self) -> SteamClientState {
            *self.state.borrow()
        }

        fn wants(&self) -> Option<bool> {
            *self.wants.borrow()
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl SteamRuntime for FakeSteam {
        fn client_state(&self) -> SteamClientState {
            self.state()
        }

        fn wants_offline(&self) -> Option<bool> {
            self.wants()
        }

        fn set_wants_offline(&self, value: bool) -> Result<()> {
            self.calls.borrow_mut().push(format!("set:{value}"));
            if self.start_before_set.replace(false) {
                *self.state.borrow_mut() = SteamClientState::RunningOnline;
                bail!("Close Steam before changing the offline mode.");
            }
            if self.fail_set.get() > 0 {
                self.fail_set.set(self.fail_set.get() - 1);
                bail!("set failed");
            }
            if matches!(
                self.state(),
                SteamClientState::RunningOnline | SteamClientState::RunningOffline
            ) {
                bail!("set while running");
            }
            *self.wants.borrow_mut() = Some(value);
            Ok(())
        }

        fn start_client(&self, minimized: bool) -> Result<()> {
            self.calls.borrow_mut().push(format!("start:{minimized}"));
            if self.fail_start.get() > 0 {
                self.fail_start.set(self.fail_start.get() - 1);
                bail!("start failed");
            }
            if self.start_noop.get() {
                return Ok(());
            }
            let next = match self.start_override.borrow_mut().take() {
                Some(state) => state,
                None if self.wants() == Some(true) => SteamClientState::RunningOffline,
                None => SteamClientState::RunningOnline,
            };
            *self.state.borrow_mut() = next;
            Ok(())
        }

        fn shutdown_client(&self) -> Result<()> {
            self.calls.borrow_mut().push("shutdown".into());
            if self.fail_shutdown.get() > 0 {
                self.fail_shutdown.set(self.fail_shutdown.get() - 1);
                bail!("shutdown failed");
            }
            if !self.shutdown_noop.get() {
                *self.state.borrow_mut() = SteamClientState::Stopped;
            }
            Ok(())
        }

        fn wait_timeout(&self) -> Duration {
            self.wait_timeout.get()
        }
    }

    fn write_appmanifest(
        steamapps: &Path,
        appid: u32,
        name: &str,
        flags: u64,
        downloaded: u64,
        total: u64,
    ) {
        std::fs::create_dir_all(steamapps).unwrap();
        let content = format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"BytesDownloaded\"\t\t\"{downloaded}\"\n\t\"BytesToDownload\"\t\t\"{total}\"\n}}\n"
        );
        std::fs::write(steamapps.join(format!("appmanifest_{appid}.acf")), content).unwrap();
    }

    fn write_content_log(root: &Path, body: &str) {
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(root.join("logs/content_log.txt"), body).unwrap();
    }

    fn write_partial_download(root: &Path, appid: u32) {
        let dir = root.join(format!("steamapps/downloading/{appid}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("partial.bin"), b"partial").unwrap();
    }

    fn write_library_folders(root: &Path, libraries: &[&Path]) {
        let mut body = String::from("\"libraryfolders\"\n{\n");
        for (index, library) in libraries.iter().enumerate() {
            body.push_str(&format!(
                "\t\"{}\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n",
                index + 1,
                library.display()
            ));
        }
        body.push_str("}\n");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), body).unwrap();
    }

    #[test]
    fn steam_launch_types_serialize_and_deserialize_camel_case() {
        for (text, want) in [
            ("\"auto\"", SteamLaunchChoice::Auto),
            ("\"restartOffline\"", SteamLaunchChoice::RestartOffline),
            ("\"continueOnline\"", SteamLaunchChoice::ContinueOnline),
        ] {
            let got: SteamLaunchChoice = serde_json::from_str(text).unwrap();
            assert_eq!(got, want);
        }
        assert!(serde_json::from_str::<SteamLaunchChoice>("\"restart_offline\"").is_err());

        let check = SteamLaunchCheck {
            client: SteamClientState::RunningOnline,
            downloads: vec![SteamDownload {
                app_id: 7,
                name: "Game".into(),
                state: SteamDownloadState::Downloading,
                downloaded_bytes: 10,
                total_bytes: 20,
            }],
        };
        let value = serde_json::to_value(&check).unwrap();
        assert_eq!(value["client"], "runningOnline");
        assert_eq!(value["downloads"][0]["appId"], 7);
        assert_eq!(value["downloads"][0]["name"], "Game");
        assert_eq!(value["downloads"][0]["state"], "downloading");
        assert_eq!(value["downloads"][0]["downloadedBytes"], 10);
        assert_eq!(value["downloads"][0]["totalBytes"], 20);
        assert_eq!(
            serde_json::to_string(&SteamDownloadState::Queued).unwrap(),
            "\"queued\""
        );
    }

    #[test]
    fn download_detection_uses_latest_content_log_state_per_app_id() {
        let home = temp_dir("downloads-log");
        let root = make_client(&home);
        let steamapps = root.join("steamapps");
        write_appmanifest(&steamapps, 100, "Finished", 256, 5, 100);
        write_appmanifest(&steamapps, 200, "Paused", 256, 20, 100);
        write_appmanifest(&steamapps, 300, "Running", 4, 10, 100);
        write_appmanifest(&steamapps, 400, "Queued", 4, 0, 100);
        write_content_log(
            &root,
            "[2024-01-01 10:00:00] AppID 100 state changed : Fully Installed -> Update Running\n\
             [2024-01-01 10:00:01] AppID 100 state changed : Update Running -> Fully Installed\n\
             [2024-01-01 10:00:02] AppID 200 state changed : Fully Installed -> Update Running\n\
             [2024-01-01 10:00:03] AppID 200 state changed : Update Running -> Update Paused\n\
             [2024-01-01 10:00:04] AppID 300 state changed : Fully Installed -> Update Running\n\
             [2024-01-01 10:00:05] AppID 400 state changed : Fully Installed -> Update Queued\n\
             [2024-01-01 10:00:06] AppID 500 state changed : Fully Installed -> Update Started\n",
        );

        let downloads = detect_downloads_in(&root);
        assert_eq!(
            downloads,
            vec![
                SteamDownload {
                    app_id: 300,
                    name: "Running".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 10,
                    total_bytes: 100,
                },
                SteamDownload {
                    app_id: 400,
                    name: "Queued".into(),
                    state: SteamDownloadState::Queued,
                    downloaded_bytes: 0,
                    total_bytes: 100,
                },
                SteamDownload {
                    app_id: 500,
                    name: "App 500".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 0,
                    total_bytes: 0,
                },
            ]
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn download_detection_uses_manifests_downloading_dir_and_library_folders() {
        let home = temp_dir("downloads-manifest");
        let root = make_client(&home);
        let steamapps = root.join("steamapps");
        write_appmanifest(&steamapps, 500, "Running Game", 256, 40, 100);
        write_appmanifest(&steamapps, 501, "Queued Game", 8, 0, 50);
        write_appmanifest(&steamapps, 502, "Paused Game", 512 | 2, 30, 100);
        write_appmanifest(&steamapps, 503, "Installed Game", 4, 100, 100);
        write_appmanifest(&steamapps, 504, "Started Game", 1024 | 2, 1, 10);
        write_appmanifest(&steamapps, 600, "Downloading Dir", 4, 0, 10);
        write_appmanifest(&steamapps, 601, "Empty Dir", 4, 0, 10);
        write_partial_download(&root, 600);
        std::fs::create_dir_all(root.join("steamapps/downloading/601")).unwrap();
        write_partial_download(&root, 502);

        let library = home.join("SteamLibrary");
        write_appmanifest(&library.join("steamapps"), 700, "Library Game", 256, 7, 70);
        write_partial_download(&library, 700);
        write_library_folders(&root, &[&library]);

        let downloads = detect_downloads_in(&root);
        assert_eq!(
            downloads,
            vec![
                SteamDownload {
                    app_id: 500,
                    name: "Running Game".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 40,
                    total_bytes: 100,
                },
                SteamDownload {
                    app_id: 501,
                    name: "Queued Game".into(),
                    state: SteamDownloadState::Queued,
                    downloaded_bytes: 0,
                    total_bytes: 50,
                },
                SteamDownload {
                    app_id: 504,
                    name: "Started Game".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 1,
                    total_bytes: 10,
                },
                SteamDownload {
                    app_id: 600,
                    name: "Downloading Dir".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 0,
                    total_bytes: 10,
                },
                SteamDownload {
                    app_id: 700,
                    name: "Library Game".into(),
                    state: SteamDownloadState::Downloading,
                    downloaded_bytes: 7,
                    total_bytes: 70,
                },
            ]
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn launch_check_returns_downloads_only_while_steam_is_running() {
        let home = temp_dir("check-running");
        let root = make_client(&home);
        write_loginusers(&root, LOGINUSERS);
        write_appmanifest(&root.join("steamapps"), 800, "Active Game", 256, 1, 2);
        let proc_root = temp_dir("check-proc");

        let stopped = launch_check_in(&home, &proc_root);
        assert_eq!(stopped.client, SteamClientState::Stopped);
        assert!(stopped.downloads.is_empty());

        fake_running_steam(&home, &proc_root, 4242, &root.join("steam.pipe"));
        let online = launch_check_in(&home, &proc_root);
        assert_eq!(online.client, SteamClientState::RunningOnline);
        assert_eq!(
            online.downloads,
            vec![SteamDownload {
                app_id: 800,
                name: "Active Game".into(),
                state: SteamDownloadState::Downloading,
                downloaded_bytes: 1,
                total_bytes: 2,
            }]
        );

        write_loginusers(&root, LOGINUSERS_OFFLINE);
        let offline = launch_check_in(&home, &proc_root);
        assert_eq!(offline.client, SteamClientState::RunningOffline);
        assert_eq!(offline.downloads, online.downloads);

        let missing = temp_dir("check-missing");
        let not_found = launch_check_in(&missing, &proc_root);
        assert_eq!(not_found.client, SteamClientState::NotFound);
        assert!(not_found.downloads.is_empty());

        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(proc_root).unwrap();
        std::fs::remove_dir_all(missing).unwrap();
    }

    #[test]
    fn steam_start_and_shutdown_commands_use_only_supported_flags() {
        let script = Path::new("/tmp/steam.sh");
        let normal = start_command(script, false);
        assert_eq!(normal.get_program(), OsStr::new("/tmp/steam.sh"));
        assert!(normal.get_args().next().is_none());
        let silent = start_command(script, true);
        let silent_args: Vec<_> = silent
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(silent_args, vec!["-silent"]);
        let shutdown = shutdown_command(script);
        let shutdown_args: Vec<_> = shutdown
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(shutdown_args, vec!["-shutdown"]);

        for command in [&normal, &silent, &shutdown] {
            let rendered = format!("{:?}", command);
            for forbidden in ["-offline", "-offlinemode", "steam://"] {
                assert!(
                    !rendered.contains(forbidden),
                    "unsupported Steam invocation: {rendered}"
                );
            }
        }
    }

    #[test]
    fn prepare_launch_is_noop_for_non_steam_disabled_or_not_found() {
        let cases = [
            (Platform::Gog, true, SteamClientState::Stopped, None),
            (Platform::Steam, false, SteamClientState::Stopped, None),
            (Platform::Steam, true, SteamClientState::NotFound, None),
            (
                Platform::Steam,
                true,
                SteamClientState::RunningOnline,
                Some(SteamLaunchChoice::ContinueOnline),
            ),
            (
                Platform::Steam,
                true,
                SteamClientState::RunningOffline,
                None,
            ),
            (
                Platform::Steam,
                true,
                SteamClientState::RunningOffline,
                Some(SteamLaunchChoice::RestartOffline),
            ),
        ];
        for (platform, auto, state, choice) in cases {
            let fake = FakeSteam::new(state, Some(false));
            let record = prepare_launch_with(&fake, platform, auto, true, choice).unwrap();
            assert_eq!(record, SteamRunRestore::unmanaged());
            assert!(
                fake.calls().is_empty(),
                "no Steam side effects for {state:?}"
            );
        }
    }

    #[test]
    fn prepare_launch_starts_stopped_steam_offline_and_restore_stops_it() {
        let fake = FakeSteam::new(SteamClientState::Stopped, Some(false));
        let record = prepare_launch_with(&fake, Platform::Steam, true, true, None).unwrap();
        assert_eq!(
            record,
            SteamRunRestore {
                managed: true,
                original_wants_offline: Some(false),
                was_running_before: false,
                minimized: true,
            }
        );
        assert_eq!(fake.calls(), vec!["set:true", "start:true"]);
        assert_eq!(fake.state(), SteamClientState::RunningOffline);
        assert_eq!(fake.wants(), Some(true));

        restore_after_game_with(&record, &fake).unwrap();
        assert_eq!(fake.state(), SteamClientState::Stopped);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(
            fake.calls(),
            vec!["set:true", "start:true", "shutdown", "set:false"]
        );
    }

    #[test]
    fn prepare_launch_restarts_online_steam_offline_and_restores_it_online() {
        let fake = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        let record = prepare_launch_with(
            &fake,
            Platform::Steam,
            true,
            true,
            Some(SteamLaunchChoice::RestartOffline),
        )
        .unwrap();
        assert_eq!(
            record,
            SteamRunRestore {
                managed: true,
                original_wants_offline: Some(false),
                was_running_before: true,
                minimized: true,
            }
        );
        assert_eq!(fake.calls(), vec!["shutdown", "set:true", "start:true"]);
        assert_eq!(fake.state(), SteamClientState::RunningOffline);
        assert_eq!(fake.wants(), Some(true));

        restore_after_game_with(&record, &fake).unwrap();
        assert_eq!(fake.state(), SteamClientState::RunningOnline);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(
            fake.calls(),
            vec![
                "shutdown",
                "set:true",
                "start:true",
                "shutdown",
                "set:false",
                "start:true"
            ]
        );
    }

    #[test]
    fn prepare_launch_running_online_with_auto_requires_a_choice() {
        for choice in [None, Some(SteamLaunchChoice::Auto)] {
            let fake = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
            let error =
                prepare_launch_with(&fake, Platform::Steam, true, true, choice).unwrap_err();
            assert!(
                error.to_string().contains("Steam is running online")
                    && error.to_string().contains("Close Steam"),
                "unexpected error: {error:#}"
            );
            assert!(fake.calls().is_empty());
            assert_eq!(fake.state(), SteamClientState::RunningOnline);
        }
    }

    #[test]
    fn prepare_launch_rolls_back_offline_preseed_when_start_fails() {
        let fake = FakeSteam::new(SteamClientState::Stopped, Some(false));
        fake.fail_next_start();
        let error = prepare_launch_with(&fake, Platform::Steam, true, false, None).unwrap_err();
        assert!(
            format!("{error:#}").contains("start failed"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::Stopped);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(fake.calls(), vec!["set:true", "start:false", "set:false"]);
    }

    #[test]
    fn prepare_launch_leaves_concurrently_started_steam_untouched_when_set_fails() {
        let fake = FakeSteam::new(SteamClientState::Stopped, Some(false));
        fake.start_before_set.set(true);
        let error = prepare_launch_with(&fake, Platform::Steam, true, false, None).unwrap_err();
        assert!(
            format!("{error:#}").contains("Close Steam before changing the offline mode"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::RunningOnline);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(fake.calls(), vec!["set:true"]);
    }

    #[test]
    fn prepare_launch_rolls_back_when_started_online_instead_of_offline() {
        let fake = FakeSteam::new(SteamClientState::Stopped, Some(false));
        *fake.start_override.borrow_mut() = Some(SteamClientState::RunningOnline);
        let error = prepare_launch_with(&fake, Platform::Steam, true, true, None).unwrap_err();
        assert!(
            error.to_string().contains("offline"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::Stopped);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(
            fake.calls(),
            vec!["set:true", "start:true", "shutdown", "set:false"]
        );
    }

    #[test]
    fn prepare_launch_rolls_back_restart_failures_to_online_steam() {
        let start_failure = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        start_failure.fail_next_start();
        assert!(prepare_launch_with(
            &start_failure,
            Platform::Steam,
            true,
            true,
            Some(SteamLaunchChoice::RestartOffline)
        )
        .is_err());
        assert_eq!(start_failure.state(), SteamClientState::RunningOnline);
        assert_eq!(start_failure.wants(), Some(false));
        assert_eq!(
            start_failure.calls(),
            vec![
                "shutdown",
                "set:true",
                "start:true",
                "set:false",
                "start:true"
            ]
        );

        let set_failure = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        set_failure.fail_next_set();
        assert!(prepare_launch_with(
            &set_failure,
            Platform::Steam,
            true,
            false,
            Some(SteamLaunchChoice::RestartOffline)
        )
        .is_err());
        assert_eq!(set_failure.state(), SteamClientState::RunningOnline);
        assert_eq!(set_failure.wants(), Some(false));
        assert_eq!(
            set_failure.calls(),
            vec!["shutdown", "set:true", "start:false"]
        );

        let shutdown_failure = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        shutdown_failure.fail_next_shutdown();
        assert!(prepare_launch_with(
            &shutdown_failure,
            Platform::Steam,
            true,
            false,
            Some(SteamLaunchChoice::RestartOffline)
        )
        .is_err());
        assert_eq!(shutdown_failure.state(), SteamClientState::RunningOnline);
        assert_eq!(shutdown_failure.calls(), vec!["shutdown"]);
    }

    #[test]
    fn prepare_launch_waits_bounded_for_steam_shutdown_and_rolls_back() {
        let fake = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        fake.shutdown_noop.set(true);
        fake.wait_timeout.set(Duration::ZERO);
        let error = prepare_launch_with(
            &fake,
            Platform::Steam,
            true,
            false,
            Some(SteamLaunchChoice::RestartOffline),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("Steam did not stop in time"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::RunningOnline);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(fake.calls(), vec!["shutdown"]);
    }

    #[test]
    fn prepare_launch_waits_bounded_for_steam_start_and_rolls_back() {
        let fake = FakeSteam::new(SteamClientState::Stopped, Some(false));
        fake.start_noop.set(true);
        fake.wait_timeout.set(Duration::ZERO);
        let error = prepare_launch_with(&fake, Platform::Steam, true, true, None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Steam did not start in offline mode in time"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::Stopped);
        assert_eq!(fake.wants(), Some(false));
        assert_eq!(fake.calls(), vec!["set:true", "start:true", "set:false"]);
    }

    #[test]
    fn restore_after_game_handles_steam_stopped_during_the_game() {
        let stopped_with_managed = FakeSteam::new(SteamClientState::Stopped, Some(true));
        let record = SteamRunRestore {
            managed: true,
            original_wants_offline: Some(false),
            was_running_before: false,
            minimized: true,
        };
        restore_after_game_with(&record, &stopped_with_managed).unwrap();
        assert_eq!(stopped_with_managed.state(), SteamClientState::Stopped);
        assert_eq!(stopped_with_managed.wants(), Some(false));
        assert_eq!(stopped_with_managed.calls(), vec!["set:false"]);

        let stopped_with_online_before = FakeSteam::new(SteamClientState::Stopped, Some(true));
        let online_record = SteamRunRestore {
            managed: true,
            original_wants_offline: Some(false),
            was_running_before: true,
            minimized: false,
        };
        restore_after_game_with(&online_record, &stopped_with_online_before).unwrap();
        assert_eq!(
            stopped_with_online_before.state(),
            SteamClientState::RunningOnline
        );
        assert_eq!(stopped_with_online_before.wants(), Some(false));
        assert_eq!(
            stopped_with_online_before.calls(),
            vec!["set:false", "start:false"]
        );
    }

    #[test]
    fn restore_after_game_reports_failure_without_swallowing_it() {
        let fake = FakeSteam::new(SteamClientState::RunningOffline, Some(true));
        fake.fail_next_shutdown();
        let record = SteamRunRestore {
            managed: true,
            original_wants_offline: Some(false),
            was_running_before: false,
            minimized: true,
        };
        let error = restore_after_game_with(&record, &fake).unwrap_err();
        assert!(
            format!("{error:#}").contains("shutdown failed"),
            "unexpected error: {error:#}"
        );
        assert_eq!(fake.state(), SteamClientState::RunningOffline);
        assert_eq!(fake.wants(), Some(true));

        let unmanaged = FakeSteam::new(SteamClientState::RunningOnline, Some(false));
        restore_after_game_with(&SteamRunRestore::unmanaged(), &unmanaged).unwrap();
        assert!(unmanaged.calls().is_empty());
    }
}
