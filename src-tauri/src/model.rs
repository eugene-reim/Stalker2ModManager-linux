//! Persisted data model (state.json).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Steam,
    GamePass,
    Gog,
    Epic,
    #[default]
    Unknown,
}

fn yes() -> bool {
    true
}

/// Everything an S2MM-managed game launch needs, entered manually or imported.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameProfile {
    /// Game folder (`.../STALKER2`).
    pub root: String,
    pub prefix: String,
    /// Runner directory containing the Proton script.
    pub runner: String,
    pub wine: String,
    /// Absolute path of the Windows executable.
    pub exe: String,
    /// User-defined title shown in the launch target selector.
    #[serde(default)]
    pub title: Option<String>,
    /// Optional working folder for the game; defaults to the executable parent.
    #[serde(default)]
    pub work_dir: Option<String>,
    /// Hide the game target from the launch menu.
    #[serde(default)]
    pub hidden: bool,
    pub env: BTreeMap<String, String>,
    pub overrides: BTreeMap<String, String>,
    /// Lutris database id this profile was imported from.
    pub lutris_id: Option<u64>,
    pub imported_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SteamSetupSuggestion {
    pub exe: String,
    pub prefix: String,
    pub runner: String,
}

/// Curated MangoHud overlay options rendered into `<data>/mangohud.conf`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MangoHudSettings {
    pub enabled: bool,
    pub fps: bool,
    pub frame_timing: bool,
    pub low_1_percent: bool,
    pub low_0_1_percent: bool,
    pub frame_count: bool,
    pub refresh_rate: bool,
    pub gpu_stats: bool,
    pub gpu_temp: bool,
    pub gpu_junction_temp: bool,
    pub gpu_core_clock: bool,
    pub gpu_mem_clock: bool,
    pub gpu_power: bool,
    pub gpu_fan: bool,
    pub cpu_stats: bool,
    pub cpu_temp: bool,
    pub cpu_mhz: bool,
    pub cpu_power: bool,
    pub core_load: bool,
    pub core_bars: bool,
    pub vram: bool,
    pub ram: bool,
    pub swap: bool,
    pub procmem: bool,
    pub gpu_name: bool,
    pub vulkan_driver: bool,
    pub wine: bool,
    pub engine_version: bool,
    pub throttling_status: bool,
    pub time: bool,
    pub battery: bool,
    pub resolution: bool,
    pub position: String,
    pub font_size: u32,
    pub background_alpha: f32,
    pub compact: bool,
    pub horizontal: bool,
    pub text_outline: bool,
    pub fps_limit: u32,
    pub extra: String,
}

impl Default for MangoHudSettings {
    fn default() -> Self {
        MangoHudSettings {
            enabled: false,
            fps: true,
            frame_timing: true,
            low_1_percent: true,
            low_0_1_percent: false,
            frame_count: false,
            refresh_rate: false,
            gpu_stats: true,
            gpu_temp: true,
            gpu_junction_temp: false,
            gpu_core_clock: false,
            gpu_mem_clock: false,
            gpu_power: false,
            gpu_fan: false,
            cpu_stats: true,
            cpu_temp: false,
            cpu_mhz: false,
            cpu_power: false,
            core_load: false,
            core_bars: false,
            vram: false,
            ram: false,
            swap: false,
            procmem: false,
            gpu_name: false,
            vulkan_driver: false,
            wine: false,
            engine_version: false,
            throttling_status: false,
            time: false,
            battery: false,
            resolution: false,
            position: "top-left".into(),
            font_size: 24,
            background_alpha: 0.5,
            compact: false,
            horizontal: false,
            text_outline: false,
            fps_limit: 0,
            extra: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub game_path: Option<String>,
    pub platform: Platform,
    /// Overrides the auto-detected `%LOCALAPPDATA%\Stalker2\Saved\Config\<Platform>` folder.
    pub config_dir: Option<String>,
    pub launch_args: String,
    /// Saved launch configuration; the game launcher never reads Lutris.
    pub game_profile: Option<GameProfile>,
    /// Append `_P` to planned/VFS target pak names so they get patch priority over the base game.
    /// Only used in flat mode; preserve mode keeps the archive's names.
    #[serde(default = "yes")]
    pub add_p_suffix: bool,
    /// Keep the archive's file names and subfolders instead of flattening paks into
    /// numbered names in `~mods`. This is the MO2-style default.
    #[serde(default = "yes")]
    pub preserve_structure: bool,
    /// Overrides the default `<data>/mods` library folder.
    pub library_dir: Option<String>,
    pub nexus_api_key: Option<String>,
    pub nxm_handler: bool,
    /// The nxm:// command that was registered before we took over, restored on disable.
    pub nxm_previous: Option<String>,
    #[serde(default = "yes")]
    pub auto_install_downloads: bool,
    #[serde(default = "yes")]
    pub check_updates_on_start: bool,
    /// Keep Engine.ini read-only so the game does not overwrite the tweaks on exit.
    #[serde(default = "yes")]
    pub protect_engine_ini: bool,
    /// "auto" (system language), "en" or "ru".
    #[serde(default = "auto_language")]
    pub language: String,
    #[serde(default = "yes")]
    pub collapsible_separators: bool,
    #[serde(default = "yes")]
    pub separator_summary: bool,
    #[serde(default = "yes")]
    pub separator_scrollbar_colors: bool,
    #[serde(default = "yes")]
    pub mod_scrollbar_marks: bool,
    /// Last separator color chosen in S2MM, reused for new separators.
    pub last_separator_color: Option<String>,
    /// MangoHud overlay settings rendered into `<data>/mangohud.conf`.
    pub mangohud: MangoHudSettings,
    /// Start the native Steam client in offline mode when S2MM launches the game.
    #[serde(default)]
    pub steam_auto_start_offline: bool,
    /// Start Steam minimized (`steam.sh -silent`) when S2MM starts the client.
    #[serde(default)]
    pub steam_start_minimized: bool,
}

fn auto_language() -> String {
    "auto".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_path: None,
            platform: Platform::Unknown,
            config_dir: None,
            launch_args: String::new(),
            game_profile: None,
            add_p_suffix: true,
            preserve_structure: true,
            nexus_api_key: None,
            nxm_handler: false,
            nxm_previous: None,
            auto_install_downloads: true,
            check_updates_on_start: true,
            library_dir: None,
            language: auto_language(),
            collapsible_separators: true,
            separator_summary: true,
            separator_scrollbar_colors: true,
            mod_scrollbar_marks: true,
            last_separator_color: None,
            protect_engine_ini: true,
            mangohud: MangoHudSettings::default(),
            steam_auto_start_offline: false,
            steam_start_minimized: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NexusRef {
    pub game_domain: String,
    pub mod_id: u64,
    pub file_id: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<u64>,
    pub checked_at: u64,
}

/// Maps a file or folder inside the staged mod (`src`, relative to the content root)
/// to a logical destination (`dest`) that is later classified into a game path.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileMap {
    pub src: String,
    pub dest: String,
    #[serde(default)]
    pub priority: i32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    ExactlyOne,
    AtMostOne,
    AtLeastOne,
    Any,
    All,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModOption {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Image path relative to the content root.
    pub image: Option<String>,
    #[serde(default)]
    pub files: Vec<FileMap>,
    #[serde(default)]
    pub default_selected: bool,
    /// FOMOD condition flags set when this option is chosen.
    #[serde(default)]
    pub flags: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OptionGroup {
    pub id: String,
    pub name: String,
    pub step: Option<String>,
    pub kind: GroupKind,
    pub options: Vec<ModOption>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Conditional {
    /// true = all dependencies must match, false = any.
    pub all: bool,
    pub flags: Vec<(String, String)>,
    pub files: Vec<FileMap>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModLayout {
    /// Content root relative to the mod folder ("" = the folder itself).
    pub root: String,
    pub fomod: bool,
    pub base: Vec<FileMap>,
    pub groups: Vec<OptionGroup>,
    #[serde(default)]
    pub conditionals: Vec<Conditional>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub summary: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub installed_at: u64,
    pub updated_at: u64,
    pub archive_name: Option<String>,
    pub nexus: Option<NexusRef>,
    pub picture_url: Option<String>,
    pub layout: ModLayout,
    /// Files are stored under `<mod folder>/<root>/<rel>` and mapped with the
    /// shared root table instead of the logical-layout classifier.
    #[serde(default)]
    pub root_layout: bool,
    /// group id -> selected option ids
    #[serde(default)]
    pub selection: BTreeMap<String, Vec<String>>,
    /// Logical file paths that are selected but should not be installed.
    #[serde(default)]
    pub excluded_files: BTreeSet<String>,
    /// Logical DLL path -> injection file name it should be deployed as.
    #[serde(default)]
    pub dll_targets: BTreeMap<String, String>,
    /// Unclassified logical file path -> game-relative target path chosen by the user.
    #[serde(default)]
    pub forced_files: BTreeMap<String, String>,
    /// Unclassified logical folder path -> game-relative target folder.
    #[serde(default)]
    pub forced_dirs: BTreeMap<String, String>,
    /// This entry is a patch generated from another mod (for example by a tool that
    /// rewrites a pak). It keeps its own library files but deploys them at the base
    /// mod's target paths, so exactly one file wins instead of two copies loading.
    #[serde(default)]
    pub generated_from: Option<String>,
    /// Logical file path -> fixed game-relative target. Overrides the normal
    /// classifier; used by generated patches.
    #[serde(default)]
    pub fixed_targets: BTreeMap<String, String>,
    /// The mod has options the user has not confirmed yet.
    #[serde(default)]
    pub needs_setup: bool,
    #[serde(default)]
    pub update: Option<UpdateInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub path: String,
    pub args: String,
    pub work_dir: Option<String>,
    /// Hide the tool from the launch menu.
    #[serde(default)]
    pub hidden: bool,
}

/// Game target fields edited in the unified launch settings dialog.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameLaunchTargetDraft {
    pub name: String,
    pub exe: String,
    pub work_dir: Option<String>,
    pub args: String,
    pub hidden: bool,
}

/// Tool target fields edited in the unified launch settings dialog. An empty
/// `id` marks a new tool whose id is generated on save.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolLaunchTargetDraft {
    pub id: String,
    pub name: String,
    pub path: String,
    pub args: String,
    pub work_dir: Option<String>,
    pub hidden: bool,
}

/// Complete ordered launch-target draft saved in one atomic commit.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchTargetsDraft {
    pub game: GameLaunchTargetDraft,
    pub tools: Vec<ToolLaunchTargetDraft>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Db {
    pub version: u32,
    pub settings: Settings,
    pub mods: Vec<ModEntry>,
    /// Folder name of the active profile under `<data>/profiles/`.
    pub active_profile: String,
    pub tools: Vec<Tool>,
}

impl Default for Db {
    fn default() -> Self {
        Db {
            version: 2,
            settings: Settings::default(),
            mods: Vec::new(),
            active_profile: "Default".into(),
            tools: Vec::new(),
        }
    }
}

impl Db {
    pub fn find_mod(&self, id: &str) -> Option<&ModEntry> {
        self.mods.iter().find(|m| m.id == id)
    }

    pub fn find_mod_mut(&mut self, id: &str) -> Option<&mut ModEntry> {
        self.mods.iter_mut().find(|m| m.id == id)
    }

    /// Cleans up stale update notices and keeps the v2 version marker. Profiles
    /// live in `profiles/` and are normalized by the persistence layer.
    pub fn normalize(&mut self) {
        self.version = 2;
        if self.active_profile.trim().is_empty() {
            self.active_profile = "Default".into();
        }
        for m in &mut self.mods {
            let stale = m.update.as_ref().is_some_and(|update| {
                update.available
                    && match (&update.latest_version, &m.version) {
                        (Some(latest), Some(current)) => {
                            !crate::util::version_is_newer(latest, current)
                        }
                        _ => false,
                    }
            });
            if stale {
                m.update = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_launch_method_setting_loads_safely_and_is_not_saved() {
        let default = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            default.get("launchMethod").is_none(),
            "default settings must not contain launchMethod: {default}"
        );
        for value in ["auto", "proton", "steam", "direct", "lutris"] {
            let legacy: Settings = serde_json::from_value(serde_json::json!({"launchMethod": value}))
                .unwrap_or_else(|e| panic!("legacy launchMethod={value} must load without error: {e}"));
            let saved = serde_json::to_value(legacy).unwrap();
            assert!(
                saved.get("launchMethod").is_none(),
                "legacy launchMethod={value} must be dropped when saved: {saved}"
            );
            assert_eq!(saved, default, "legacy launchMethod={value} must not change settings");
        }
    }

    #[test]
    fn legacy_vfs_staging_setting_loads_safely_and_is_not_saved() {
        let default = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            default.get("vfsStaging").is_none(),
            "default settings must not contain vfsStaging: {default}"
        );
        for enabled in [true, false] {
            let legacy: Settings =
                serde_json::from_value(serde_json::json!({"vfsStaging": enabled}))
                    .expect("legacy vfsStaging must load without error");
            let saved = serde_json::to_value(legacy).unwrap();
            assert!(
                saved.get("vfsStaging").is_none(),
                "legacy vfsStaging must be dropped when saved: {saved}"
            );
            assert_eq!(saved, default, "legacy vfsStaging must not change settings");
        }
    }

    #[test]
    fn legacy_use_hardlinks_setting_loads_safely_and_is_not_saved() {
        let default = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            default.get("useHardlinks").is_none(),
            "default settings must not contain useHardlinks: {default}"
        );
        for enabled in [true, false] {
            let legacy: Settings = serde_json::from_value(serde_json::json!({"useHardlinks": enabled}))
                .expect("legacy useHardlinks must load without error");
            let saved = serde_json::to_value(legacy).unwrap();
            assert!(
                saved.get("useHardlinks").is_none(),
                "legacy useHardlinks must be dropped when saved: {saved}"
            );
            assert_eq!(saved, default, "legacy useHardlinks must not change settings");
        }
    }

    #[test]
    fn legacy_separator_highlight_group_setting_loads_safely_and_is_not_saved() {
        let default = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            default.get("separatorHighlightGroup").is_none(),
            "default settings must not contain separatorHighlightGroup: {default}"
        );
        for enabled in [true, false] {
            let legacy: Settings = serde_json::from_value(serde_json::json!({
                "separatorHighlightGroup": enabled
            }))
            .expect("legacy separatorHighlightGroup must load without error");
            let saved = serde_json::to_value(legacy).unwrap();
            assert!(
                saved.get("separatorHighlightGroup").is_none(),
                "legacy separatorHighlightGroup must be dropped when saved: {saved}"
            );
            assert_eq!(
                saved, default,
                "legacy separatorHighlightGroup must not change settings"
            );
        }
    }

    #[test]
    fn default_db_is_v2_with_default_profile_folder() {
        let db = Db::default();
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Default");
        assert!(db.mods.is_empty());
        assert!(db.tools.is_empty());
        let saved = serde_json::to_value(&db).unwrap();
        assert!(saved.get("profiles").is_none(), "v2 state must not store profiles: {saved}");
    }

    #[test]
    fn normalize_keeps_v2_and_clears_stale_update_notice() {
        let mut db = Db::default();
        let mut entry: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "version": "1.0", "installedAt": 0, "updatedAt": 0,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap();
        entry.update = Some(UpdateInfo {
            available: true,
            latest_version: Some("0.9".into()),
            latest_file_id: None,
            checked_at: 0,
        });
        db.mods.push(entry);
        db.version = 1;
        db.active_profile = String::new();
        db.normalize();
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Default");
        assert!(db.mods[0].update.is_none());
    }

    #[test]
    fn root_layout_flag_defaults_false_and_roundtrips() {
        let base = serde_json::json!({
            "id": "m",
            "name": "M",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        });
        let legacy: ModEntry = serde_json::from_value(base).unwrap();
        assert_eq!(
            serde_json::to_value(&legacy).unwrap().get("rootLayout"),
            Some(&serde_json::json!(false)),
            "existing logical-layout entries must default rootLayout to false"
        );

        let rooted: ModEntry = serde_json::from_value(serde_json::json!({
            "id": "r",
            "name": "R",
            "installedAt": 0,
            "updatedAt": 0,
            "rootLayout": true,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap();
        assert_eq!(serde_json::to_value(&rooted).unwrap()["rootLayout"], true);
    }

    #[test]
    fn settings_do_not_store_first_run_state() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        assert!(
            value.get(concat!("firstRun", "Done")).is_none(),
            "settings must not persist first-run state"
        );
        let legacy: Settings =
            serde_json::from_str(concat!(r#"{"firstRun"#, r#"Done": true}"#)).unwrap();
        assert_eq!(
            serde_json::to_value(legacy).unwrap(),
            serde_json::to_value(Settings::default()).unwrap()
        );
    }

    #[test]
    fn steam_settings_default_to_false_and_serialize_camel_case() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(value.get("steamAutoStartOffline"), Some(&serde_json::json!(false)));
        assert_eq!(value.get("steamStartMinimized"), Some(&serde_json::json!(false)));
        let defaults = Settings::default();
        assert!(!defaults.steam_auto_start_offline);
        assert!(!defaults.steam_start_minimized);
    }
    #[test]
    fn legacy_settings_without_steam_fields_load_defaults() {
        let settings: Settings = serde_json::from_value(serde_json::json!({
            "platform": "steam",
            "language": "en"
        }))
        .unwrap();
        assert!(!settings.steam_auto_start_offline);
        assert!(!settings.steam_start_minimized);
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved.get("steamAutoStartOffline"), Some(&serde_json::json!(false)));
        assert_eq!(saved.get("steamStartMinimized"), Some(&serde_json::json!(false)));
    }
    #[test]
    fn steam_settings_roundtrip() {
        let settings: Settings = serde_json::from_value(serde_json::json!({
            "steamAutoStartOffline": true,
            "steamStartMinimized": true
        }))
        .unwrap();
        assert!(settings.steam_auto_start_offline);
        assert!(settings.steam_start_minimized);
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved.get("steamAutoStartOffline"), Some(&serde_json::json!(true)));
        assert_eq!(saved.get("steamStartMinimized"), Some(&serde_json::json!(true)));
    }
    #[test]
    fn legacy_game_profile_and_tool_default_launch_target_fields() {
        let profile: GameProfile = serde_json::from_value(serde_json::json!({
            "root": "/games/Stalker 2",
            "prefix": "/prefix",
            "runner": "/runner",
            "wine": "/runner/wine",
            "exe": "/games/Stalker 2/Stalker2.exe",
            "env": {},
            "overrides": {},
            "lutrisId": null,
            "importedAt": 0
        }))
        .unwrap();
        assert_eq!(profile.title, None);
        assert_eq!(profile.work_dir, None);
        assert!(!profile.hidden);
        let saved_profile = serde_json::to_value(&profile).unwrap();
        assert_eq!(saved_profile.get("title"), Some(&serde_json::Value::Null));
        assert_eq!(saved_profile.get("workDir"), Some(&serde_json::Value::Null));
        assert_eq!(saved_profile.get("hidden"), Some(&serde_json::json!(false)));

        let tool: Tool = serde_json::from_value(serde_json::json!({
            "id": "t1",
            "name": "Tool",
            "path": "/tools/tool.exe",
            "args": "",
            "workDir": null
        }))
        .unwrap();
        assert!(!tool.hidden);
        assert_eq!(serde_json::to_value(&tool).unwrap()["hidden"], false);

        let db: Db = serde_json::from_value(serde_json::json!({
            "version": 2,
            "settings": {
                "gameProfile": {
                    "root": "/games/Stalker 2",
                    "prefix": "/prefix",
                    "runner": "/runner",
                    "exe": "/games/Stalker 2/Stalker2.exe",
                    "lutrisId": null,
                    "importedAt": 0
                }
            },
            "mods": [],
            "activeProfile": "Default",
            "tools": [{
                "id": "t1",
                "name": "Tool",
                "path": "/tools/tool.exe",
                "args": ""
            }]
        }))
        .unwrap();
        let loaded_profile = db.settings.game_profile.unwrap();
        assert_eq!(loaded_profile.title, None);
        assert_eq!(loaded_profile.work_dir, None);
        assert!(!loaded_profile.hidden);
        assert!(!db.tools[0].hidden);
    }

}
