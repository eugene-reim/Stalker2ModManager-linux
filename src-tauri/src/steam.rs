//! Native Steam client detection and `config/loginusers.vdf` handling.
use crate::tr;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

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
/// missing. Steam must be stopped. The previous file is backed up to
/// `<S2MM data>/steam-backups/loginusers.vdf` before the atomic write.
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
    crate::util::write_bytes(
        &data_dir.join("steam-backups/loginusers.vdf"),
        original.as_bytes(),
    )?;
    crate::util::write_bytes(&config_path, updated.as_bytes())?;
    if let Some(permissions) = permissions {
        let _ = std::fs::set_permissions(&config_path, permissions);
    }
    Ok(())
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
    fn set_wants_offline_rewrites_only_active_user_and_makes_backup() {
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
            LOGINUSERS_OFFLINE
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
}
