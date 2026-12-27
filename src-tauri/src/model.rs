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

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum LaunchMethod {
    /// S2MM-owned Proton/umu launch. Legacy stored `steam` maps here.
    #[default]
    #[serde(alias = "steam")]
    Auto,
    // Historical non-Steam selections still require an explicit game profile.
    #[serde(alias = "direct", alias = "lutris")]
    Proton,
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
    pub launch_method: LaunchMethod,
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
    /// MangoHud overlay settings rendered into `<data>/mangohud.conf`.
    pub mangohud: MangoHudSettings,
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
            launch_method: LaunchMethod::Auto,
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
            protect_engine_ini: true,
            mangohud: MangoHudSettings::default(),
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
    /// Content root relative to the mod's `files` folder ("" = the folder itself).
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
    /// Files are stored under `files/<root>/<rel>` and mapped with the shared
    /// root table instead of the logical-layout classifier.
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

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMod {
    pub id: String,
    pub enabled: bool,
}

/// A profile is an ordered list of mods; later entries win conflicts.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mods: Vec<ProfileMod>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub path: String,
    pub args: String,
    pub work_dir: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Db {
    pub version: u32,
    pub settings: Settings,
    pub mods: Vec<ModEntry>,
    pub profiles: Vec<Profile>,
    pub active_profile: String,
    pub tools: Vec<Tool>,
}

impl Default for Db {
    fn default() -> Self {
        Db {
            version: 1,
            settings: Settings::default(),
            mods: Vec::new(),
            profiles: vec![Profile { id: "default".into(), name: "Default".into(), mods: Vec::new() }],
            active_profile: "default".into(),
            tools: Vec::new(),
        }
    }
}

impl Db {
    pub fn profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile)
            .unwrap_or(&self.profiles[0])
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == self.active_profile)
            .unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn find_mod(&self, id: &str) -> Option<&ModEntry> {
        self.mods.iter().find(|m| m.id == id)
    }

    pub fn find_mod_mut(&mut self, id: &str) -> Option<&mut ModEntry> {
        self.mods.iter_mut().find(|m| m.id == id)
    }

    /// Makes sure every profile references every mod exactly once, at least one
    /// profile exists and the active profile is valid.
    pub fn normalize(&mut self) {
        if self.profiles.is_empty() {
            *self = Db {
                mods: std::mem::take(&mut self.mods),
                settings: self.settings.clone(),
                ..Db::default()
            };
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile) {
            self.active_profile = self.profiles[0].id.clone();
        }
        let ids: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        for p in &mut self.profiles {
            let mut seen = std::collections::HashSet::new();
            p.mods.retain(|e| ids.contains(&e.id) && seen.insert(e.id.clone()));
            for id in &ids {
                if !p.mods.iter().any(|e| &e.id == id) {
                    p.mods.push(ProfileMod { id: id.clone(), enabled: false });
                }
            }
        }
        for m in &mut self.mods {
            let stale = m.update.as_ref().is_some_and(|update| {
                update.available
                    && match (&update.latest_version, &m.version) {
                        (Some(latest), Some(current)) => !crate::util::version_is_newer(latest, current),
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
    fn saves_proton_as_a_launch_method() {
        let settings: Settings = serde_json::from_value(serde_json::json!({"launchMethod": "proton"})).unwrap();
        assert_eq!(serde_json::to_value(settings).unwrap()["launchMethod"], "proton");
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
    fn legacy_steam_launch_method_migrates_to_auto() {
        let settings: Settings = serde_json::from_value(serde_json::json!({"launchMethod": "steam"})).unwrap();
        assert_eq!(settings.launch_method, LaunchMethod::Auto);
        assert_eq!(serde_json::to_value(settings).unwrap()["launchMethod"], "auto");
    }

    #[test]
    fn default_db_has_only_the_default_profile() {
        let db = Db::default();
        assert_eq!(db.profiles.len(), 1);
        assert_eq!(db.profiles[0].id, "default");
        assert_eq!(db.profiles[0].name, "Default");
        assert!(db.profiles[0].mods.is_empty());
        assert_eq!(db.active_profile, "default");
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
    fn normalize_keeps_vanilla_as_an_ordinary_profile() {
        let mut db: Db = serde_json::from_str(
            r#"{"profiles":[{"id":"vanilla","name":"Vanilla","mods":[{"id":"a","enabled":true}]},{"id":"default","name":"Custom","mods":[{"id":"a","enabled":true}]}],"activeProfile":"default","mods":[]}"#,
        )
        .unwrap();
        db.mods.push(serde_json::from_value(serde_json::json!({
            "id":"a","name":"A","version":null,"author":null,"summary":null,"installedAt":0,"updatedAt":0,
            "archiveName":null,"nexus":null,"pictureUrl":null,"layout":{"root":"","fomod":false,"base":[],"groups":[]}
        })).unwrap());
        db.normalize();
        assert_eq!(
            db.profiles.len(),
            2,
            "normalize must not insert a built-in profile"
        );
        assert_eq!(db.profiles[0].id, "vanilla");
        assert_eq!(
            db.profiles[0].name, "Vanilla",
            "an old vanilla profile keeps its name"
        );
        assert!(
            db.profiles[0].mods[0].enabled,
            "existing profile choices are preserved"
        );
        assert_eq!(
            db.profiles[1].name, "Custom",
            "existing profile names are not rewritten"
        );
        assert_eq!(db.active_profile, "default");
    }

    #[test]
    fn normalize_does_not_insert_vanilla_and_repairs_active_profile() {
        let mut db: Db = serde_json::from_str(
            r#"{"profiles":[{"id":"default","name":"Default","mods":[]}],"activeProfile":"missing","mods":[]}"#,
        )
        .unwrap();
        db.normalize();
        assert_eq!(db.profiles.len(), 1);
        assert_eq!(db.profiles[0].id, "default");
        assert_eq!(db.profiles[0].name, "Default");
        assert_eq!(db.active_profile, "default");
    }

    #[test]
    fn normalize_fills_and_dedupes_profile_mods_and_creates_default_when_empty() {
        let mut db: Db = serde_json::from_str(
            r#"{"profiles":[{"id":"default","name":"Default","mods":[{"id":"a","enabled":true},{"id":"a","enabled":false},{"id":"gone","enabled":true}]}],"activeProfile":"default","mods":[]}"#,
        )
        .unwrap();
        for id in ["a", "b"] {
            db.mods.push(serde_json::from_value(serde_json::json!({
                "id":id,"name":id,"version":null,"author":null,"summary":null,"installedAt":0,"updatedAt":0,
                "archiveName":null,"nexus":null,"pictureUrl":null,"layout":{"root":"","fomod":false,"base":[],"groups":[]}
            })).unwrap());
        }
        db.normalize();
        assert_eq!(db.profiles.len(), 1);
        let mods = &db.profiles[0].mods;
        assert_eq!(mods.len(), 2);
        assert_eq!(mods.iter().filter(|m| m.id == "a").count(), 1);
        assert!(mods.iter().any(|m| m.id == "a" && m.enabled));
        assert!(mods.iter().any(|m| m.id == "b" && !m.enabled));
        assert!(mods.iter().all(|m| m.id != "gone"));

        let mut empty: Db =
            serde_json::from_str(r#"{"profiles":[],"activeProfile":"default","mods":[]}"#).unwrap();
        empty.mods.push(serde_json::from_value(serde_json::json!({
            "id":"a","name":"A","version":null,"author":null,"summary":null,"installedAt":0,"updatedAt":0,
            "archiveName":null,"nexus":null,"pictureUrl":null,"layout":{"root":"","fomod":false,"base":[],"groups":[]}
        })).unwrap());
        empty.normalize();
        assert_eq!(empty.profiles.len(), 1);
        assert_eq!(empty.profiles[0].id, "default");
        assert_eq!(empty.profiles[0].name, "Default");
        assert_eq!(empty.active_profile, "default");
        assert_eq!(empty.profiles[0].mods.len(), 1);
        assert!(!empty.profiles[0].mods[0].enabled);
    }
}
