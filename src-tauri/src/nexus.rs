//! Nexus Mods API v1 client, nxm:// link handling and protocol registration.

use crate::tr;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use tokio::io::AsyncWriteExt;

const API: &str = "https://api.nexusmods.com/v1";

/// Compiled with the Nexus Mods API (cargo feature `nexus`).
pub const ENABLED: bool = cfg!(feature = "nexus");


#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NexusUser {
    pub name: String,
    pub is_premium: bool,
    pub profile_url: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ModInfo {
    pub mod_id: u64,
    pub name: Option<String>,
    pub summary: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub picture_url: Option<String>,
    pub available: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileInfo {
    pub file_id: u64,
    pub name: Option<String>,
    pub version: Option<String>,
    pub file_name: Option<String>,
    pub category_name: Option<String>,
    pub size_kb: Option<u64>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileUpdate {
    pub old_file_id: u64,
    pub new_file_id: u64,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileList {
    pub files: Vec<FileInfo>,
    pub file_updates: Vec<FileUpdate>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NxmLink {
    pub game: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub key: Option<String>,
    pub expires: Option<String>,
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_nxm(url: &str) -> Result<NxmLink> {
    let rest = url
        .trim()
        .strip_prefix("nxm://")
        .ok_or_else(|| anyhow!(tr!("Kein nxm://-Link", "Not an nxm:// link", "Это не ссылка nxm://")))?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    if parts.len() < 5 || !parts[1].eq_ignore_ascii_case("mods") || !parts[3].eq_ignore_ascii_case("files") {
        bail!(tr!("Ungültiger nxm-Link: {url}", "Invalid nxm link: {url}", "Недопустимая ссылка nxm: {url}", url = url));
    }
    let mut link = NxmLink {
        game: parts[0].to_lowercase(),
        mod_id: parts[2].parse().context(tr!("Ungültige Mod-ID", "Invalid mod ID", "Недопустимый ID мода"))?,
        file_id: parts[4].parse().context(tr!("Ungültige Datei-ID", "Invalid file ID", "Недопустимый ID файла"))?,
        key: None,
        expires: None,
    };
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "key" => link.key = Some(percent_decode(v)),
                "expires" => link.expires = Some(percent_decode(v)),
                _ => {}
            }
        }
    }
    Ok(link)
}

pub struct Client {
    http: reqwest::Client,
    key: String,
}

impl Client {
    pub fn new(key: &str) -> Result<Self> {
        if !ENABLED {
            bail!(tr!("Die Nexus-Mods-Anbindung ist in dieser Version deaktiviert.", "Nexus Mods integration is disabled in this version.", "Интеграция с Nexus Mods отключена в этой версии."));
        }
        if key.trim().is_empty() {
            bail!(tr!("Kein Nexus-API-Schlüssel hinterlegt (Einstellungen → Nexus Mods).", "No Nexus API key set (Settings → Nexus Mods).", "Не задан API-ключ Nexus (Настройки → Nexus Mods)."));
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("S2MM/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Client { http, key: key.trim().to_string() })
    }

    async fn get<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T> {
        let resp = self
            .http
            .get(format!("{API}{path}"))
            .header("apikey", &self.key)
            .header("Application-Name", "S2MM")
            .header("Application-Version", env!("CARGO_PKG_VERSION"))
            .send()
            .await
            .context(tr!("Nexus Mods nicht erreichbar", "Nexus Mods not reachable", "Nexus Mods недоступен"))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let msg = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v["message"].as_str().map(|s| s.to_string()))
                .unwrap_or(body);
            match status.as_u16() {
                401 => bail!(tr!("Nexus-API-Schlüssel ungültig: {msg}", "Invalid Nexus API key: {msg}", "Недопустимый API-ключ Nexus: {msg}", msg = msg)),
                403 => bail!(tr!("Nexus verweigert den Zugriff: {msg}", "Nexus denied access: {msg}", "Nexus отклонил доступ: {msg}", msg = msg)),
                404 => bail!(tr!("Nicht auf Nexus gefunden: {msg}", "Not found on Nexus: {msg}", "Не найдено на Nexus: {msg}", msg = msg)),
                429 => bail!(tr!("Nexus-Anfragelimit erreicht, bitte später erneut versuchen.", "Nexus rate limit reached, please try again later.", "Достигнут лимит запросов Nexus, попробуйте позже.")),
                _ => bail!(tr!("Nexus-Fehler {status}: {msg}", "Nexus error {status}: {msg}", "Ошибка Nexus {status}: {msg}", status = status, msg = msg)),
            }
        }
        Ok(resp.json().await.context(tr!("Antwort von Nexus nicht lesbar", "Cannot read the Nexus response", "Не удалось прочитать ответ Nexus"))?)
    }

    pub async fn validate(&self) -> Result<NexusUser> {
        let v: serde_json::Value = self.get("/users/validate.json").await?;
        Ok(NexusUser {
            name: v["name"].as_str().unwrap_or("?").to_string(),
            is_premium: v["is_premium"].as_bool().unwrap_or(false),
            profile_url: v["profile_url"].as_str().map(|s| s.to_string()),
        })
    }

    pub async fn mod_info(&self, game: &str, mod_id: u64) -> Result<ModInfo> {
        self.get(&format!("/games/{game}/mods/{mod_id}.json")).await
    }

    pub async fn file_info(&self, game: &str, mod_id: u64, file_id: u64) -> Result<FileInfo> {
        self.get(&format!("/games/{game}/mods/{mod_id}/files/{file_id}.json")).await
    }

    pub async fn files(&self, game: &str, mod_id: u64) -> Result<FileList> {
        self.get(&format!("/games/{game}/mods/{mod_id}/files.json")).await
    }

    pub async fn download_url(&self, game: &str, mod_id: u64, file_id: u64, key: Option<&str>, expires: Option<&str>) -> Result<String> {
        let mut path = format!("/games/{game}/mods/{mod_id}/files/{file_id}/download_link.json");
        if let (Some(k), Some(e)) = (key, expires) {
            path.push_str(&format!("?key={k}&expires={e}"));
        }
        let links: Vec<serde_json::Value> = self.get(&path).await.map_err(|e| {
            if key.is_none() {
                anyhow!(tr!("{e:#}\nDirekte Downloads sind nur mit Nexus Premium möglich – nutze den Button „Mod Manager Download“ auf der Nexus-Seite.", "{e:#}\nDirect downloads require Nexus Premium – use the “Mod Manager Download” button on the Nexus page.", "{e:#}\nПрямые загрузки требуют Nexus Premium — используйте кнопку «Mod Manager Download» на странице Nexus.", e = e))
            } else {
                e
            }
        })?;
        links
            .iter()
            .find_map(|l| l["URI"].as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| anyhow!(tr!("Nexus hat keinen Download-Link geliefert", "Nexus did not return a download link", "Nexus не вернул ссылку на загрузку")))
    }

    /// Streams `url` into `dest`, reporting (received, total).
    pub async fn download(&self, url: &str, dest: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
        let resp = self.http.get(url).send().await?.error_for_status()?;
        let total = resp.content_length();
        let tmp = dest.with_extension("part");
        let mut file = tokio::fs::File::create(&tmp).await?;
        let mut received = 0u64;
        let mut stream = resp.bytes_stream();
        let mut last = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context(tr!("Download abgebrochen", "Download interrupted", "Загрузка прервана"))?;
            file.write_all(&chunk).await?;
            received += chunk.len() as u64;
            if received - last > 512 * 1024 {
                last = received;
                progress(received, total);
            }
        }
        file.flush().await?;
        drop(file);
        tokio::fs::rename(&tmp, dest).await?;
        progress(received, total.or(Some(received)));
        Ok(())
    }
}

/// Follows the file_updates chain from `file_id` to the newest file.
pub fn newest_file(list: &FileList, file_id: u64) -> Option<u64> {
    let mut cur = file_id;
    let mut changed = false;
    for _ in 0..64 {
        match list.file_updates.iter().find(|u| u.old_file_id == cur) {
            Some(u) => {
                cur = u.new_file_id;
                changed = true;
            }
            None => break,
        }
    }
    changed.then_some(cur)
}

pub fn file_name_from_url(url: &str) -> Option<String> {
    let path = url.split('?').next()?;
    let name = percent_decode(path.rsplit('/').next()?);
    (!name.is_empty()).then_some(name)
}

#[cfg(windows)]
pub fn set_protocol_handler(enable: bool, previous: Option<&str>) -> Result<Option<String>> {
    use winreg::enums::*;
    if enable && !ENABLED {
        bail!(tr!("Die Nexus-Mods-Anbindung ist in dieser Version deaktiviert.", "Nexus Mods integration is disabled in this version.", "Интеграция с Nexus Mods отключена в этой версии."));
    }
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    let ours = format!("\"{exe}\" \"%1\"");
    let current: Option<String> = hkcu
        .open_subkey("Software\\Classes\\nxm\\shell\\open\\command")
        .ok()
        .and_then(|k| k.get_value::<String, _>("").ok());
    if enable {
        let (key, _) = hkcu.create_subkey("Software\\Classes\\nxm")?;
        key.set_value("", &"URL:NXM Protocol")?;
        key.set_value("URL Protocol", &"")?;
        let (icon, _) = key.create_subkey("DefaultIcon")?;
        icon.set_value("", &format!("\"{exe}\",0"))?;
        let (cmd, _) = key.create_subkey("shell\\open\\command")?;
        cmd.set_value("", &ours)?;
        Ok(current.filter(|c| c != &ours))
    } else {
        if current.as_deref() == Some(ours.as_str()) {
            match previous {
                Some(prev) => {
                    let (cmd, _) = hkcu.create_subkey("Software\\Classes\\nxm\\shell\\open\\command")?;
                    cmd.set_value("", &prev)?;
                }
                None => {
                    let _ = hkcu.delete_subkey_all("Software\\Classes\\nxm");
                }
            }
        }
        Ok(None)
    }
}

#[cfg(target_os = "linux")]
const NXM_DESKTOP_FILE: &str = "de.s2mm.stalker2modmanager-nxm.desktop";

#[cfg(target_os = "linux")]
fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"))
}

#[cfg(target_os = "linux")]
fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

#[cfg(target_os = "linux")]
fn applications_dir() -> PathBuf {
    data_home().join("applications")
}

#[cfg(target_os = "linux")]
fn executable_path() -> Result<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        if appimage.is_file() {
            return Ok(appimage);
        }
    }
    std::env::current_exe().context(tr!(
        "S2MM-Programmdatei nicht gefunden",
        "S2MM executable not found",
        "Исполняемый файл S2MM не найден"
    ))
}

#[cfg(target_os = "linux")]
fn desktop_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
}

#[cfg(target_os = "linux")]
fn desktop_entry(exe: &Path) -> String {
    let exec = format!("\"{}\" %u", desktop_escape(&exe.to_string_lossy()));
    format!(
        "[Desktop Entry]\nType=Application\nName=S2MM\nComment=Open Nexus Mods links in S2MM\nExec={exec}\nTerminal=false\nNoDisplay=true\nMimeType=x-scheme-handler/nxm;\n"
    )
}

#[cfg(target_os = "linux")]
fn current_handler() -> Result<Option<String>> {
    let output = crate::util::external_command("xdg-mime")
        .args(["query", "default", "x-scheme-handler/nxm"])
        .output()
        .context(tr!(
            "xdg-mime nicht gefunden. Installiere xdg-utils.",
            "xdg-mime not found. Install xdg-utils.",
            "xdg-mime не найден. Установите xdg-utils."
        ))?;
    if !output.status.success() {
        return Ok(None);
    }
    let handler = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok((!handler.is_empty()).then_some(handler))
}

#[cfg(target_os = "linux")]
fn set_default_handler(handler: &str) -> Result<()> {
    let status = crate::util::external_command("xdg-mime")
        .args(["default", handler, "x-scheme-handler/nxm"])
        .status()
        .context(tr!(
            "xdg-mime nicht gefunden. Installiere xdg-utils.",
            "xdg-mime not found. Install xdg-utils.",
            "xdg-mime не найден. Установите xdg-utils."
        ))?;
    if !status.success() {
        bail!(tr!(
            "xdg-mime konnte den Handler nicht setzen",
            "xdg-mime could not set the handler",
            "xdg-mime не удалось установить обработчик"
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn update_desktop_database(dir: &Path) {
    let _ = crate::util::external_command("update-desktop-database").arg(dir).status();
}

/// Removes this scheme's entries from the user's mimeapps.list when no previous
/// handler was recorded. Other MIME types and sections are preserved.
#[cfg(target_os = "linux")]
fn remove_mime_default() {
    for path in [config_home().join("mimeapps.list"), applications_dir().join("mimeapps.list")] {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let mut section = String::new();
        let mut changed = false;
        let mut kept = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                section = trimmed.to_lowercase();
                kept.push(line.to_string());
                continue;
            }
            let is_association = section == "[default applications]" || section == "[added associations]";
            if is_association && trimmed.to_lowercase().starts_with("x-scheme-handler/nxm=") {
                changed = true;
                continue;
            }
            kept.push(line.to_string());
        }
        if changed {
            let mut body = kept.join("\n");
            if !body.ends_with('\n') {
                body.push('\n');
            }
            let _ = std::fs::write(&path, body);
        }
    }
}

#[cfg(target_os = "linux")]
pub fn set_protocol_handler(enable: bool, previous: Option<&str>) -> Result<Option<String>> {
    if enable && !ENABLED {
        bail!(tr!(
            "Die Nexus-Mods-Anbindung ist in dieser Version deaktiviert.",
            "Nexus Mods integration is disabled in this version.",
            "Интеграция с Nexus Mods отключена в этой версии."
        ));
    }
    let dir = applications_dir();
    let desktop = dir.join(NXM_DESKTOP_FILE);
    if enable {
        let exe = executable_path()?;
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&desktop, desktop_entry(&exe))?;
        let previous = current_handler()?.filter(|handler| handler != NXM_DESKTOP_FILE);
        set_default_handler(NXM_DESKTOP_FILE)?;
        update_desktop_database(&dir);
        Ok(previous)
    } else {
        let current = current_handler().unwrap_or(None);
        if current.as_deref() == Some(NXM_DESKTOP_FILE) {
            match previous.filter(|value| !value.is_empty() && *value != NXM_DESKTOP_FILE) {
                Some(prev) => set_default_handler(prev)?,
                None => remove_mime_default(),
            }
        }
        let _ = std::fs::remove_file(&desktop);
        update_desktop_database(&dir);
        Ok(None)
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn set_protocol_handler(_enable: bool, _previous: Option<&str>) -> Result<Option<String>> {
    bail!(tr!(
        "nxm-Links werden auf dieser Plattform nicht unterstützt",
        "nxm links are not supported on this platform",
        "Ссылки nxm не поддерживаются на этой платформе"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nxm() {
        let l = parse_nxm("nxm://stalker2heartofchornobyl/mods/664/files/12345?key=ab%2Dc&expires=1700000000&user_id=1").unwrap();
        assert_eq!(l.mod_id, 664);
        assert_eq!(l.file_id, 12345);
        assert_eq!(l.key.as_deref(), Some("ab-c"));
        assert_eq!(l.expires.as_deref(), Some("1700000000"));
    }

    #[test]
    fn follows_update_chain() {
        let list = FileList {
            files: vec![],
            file_updates: vec![FileUpdate { old_file_id: 1, new_file_id: 2 }, FileUpdate { old_file_id: 2, new_file_id: 5 }],
        };
        assert_eq!(newest_file(&list, 1), Some(5));
        assert_eq!(newest_file(&list, 5), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_entry_escapes_exec_path() {
        let entry = desktop_entry(Path::new("/opt/My Apps/S2MM \"x\" $HOME.AppImage"));
        assert!(entry.contains("Exec=\"/opt/My Apps/S2MM \\\"x\\\" \\$HOME.AppImage\" %u"));
        assert!(entry.contains("MimeType=x-scheme-handler/nxm;"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
    }
}
