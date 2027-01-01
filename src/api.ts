import { invoke } from "@tauri-apps/api/core";
import type {
  AppState,
  Binding,
  SaveFileInfo,
  SaveView,
  ConflictReport,
  DetectedInstall,
  Download,
  LaunchProfile,
  LaunchTargetsDraft,
  LutrisDiscovery,
  ModDetails,
  Platform,
  Settings,
  SteamLaunchCheck,
  SteamLaunchChoice,
  TweakState,
  Tool,
} from "./types";

export interface AddRejection {
  file: string;
  reason: string;
}

export interface AddResult {
  state: AppState;
  added: string[];
  errors: string[];
  rejected: AddRejection[];
}

export const api = {
  getState: () => invoke<AppState>("get_state"),
  detectGames: () => invoke<DetectedInstall[]>("detect_games"),
  detectLutrisGames: (path?: string | null) => invoke<LutrisDiscovery>("detect_lutris_games", { path: path ?? null }),
  detectProtonRunners: () => invoke<string[]>("detect_proton_runners"),
  setupSteamProfile: (path: string) => invoke<AppState>("setup_steam_profile", { path }),
  importLaunchProfile: (id: number) => invoke<AppState>("import_launch_profile", { id }),
  saveLaunchProfile: (profile: LaunchProfile) => invoke<AppState>("save_launch_profile", { ...profile }),
  saveLaunchTargets: (draft: LaunchTargetsDraft) => invoke<AppState>("save_launch_targets", { draft }),
  launchIcons: () => invoke<Record<string, string>>("launch_icons"),
  setGamePath: (path: string, platform?: Platform) => invoke<AppState>("set_game_path", { path, platform: platform ?? null }),
  saveSettings: (settings: Settings) => invoke<AppState>("save_settings", { settings }),
  setModLibrary: (path: string | null) => invoke<AppState>("set_mod_library", { path }),
  steamLaunchCheck: () => invoke<SteamLaunchCheck>("steam_launch_check"),
  runGame: (steamChoice?: SteamLaunchChoice | null) =>
    invoke<AppState>("run_game", { steamChoice: steamChoice ?? null }),
  runTool: (id: string) => invoke<AppState>("run_tool", { id }),
  stopRun: () => invoke<AppState>("stop_run"),
  checkMangoHud: () => invoke<boolean>("mangohud_installed"),
  openLocation: (what: string) => invoke<void>("open_location", { what }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),

  addMods: (paths: string[]) => invoke<AddResult>("add_mods", { paths }),
  reinstallMod: (id: string, path: string) => invoke<AppState>("reinstall_mod", { id, path }),
  reinstallFromDownload: (id: string) => invoke<AppState>("reinstall_from_download", { id }),
  removeMod: (id: string) => invoke<AppState>("remove_mod", { id }),
  removeMods: (ids: string[]) => invoke<AppState>("remove_mods", { ids }),
  setEnabled: (ids: string[], enabled: boolean) => invoke<AppState>("set_enabled", { ids, enabled }),
  reorderEntries: (ids: string[]) => invoke<AppState>("reorder_entries", { ids }),
  createSeparator: (name: string, aboveId: string | null = null) =>
    invoke<AppState>("create_separator", { name, aboveId }),
  renameSeparator: (id: string, name: string) => invoke<AppState>("rename_separator", { id, name }),
  removeSeparator: (id: string) => invoke<AppState>("remove_separator", { id }),
  setSeparatorColor: (id: string, color: string | null) => invoke<AppState>("set_separator_color", { id, color }),
  setCollapsed: (ids: string[], collapsed: boolean) => invoke<AppState>("set_collapsed", { ids, collapsed }),
  sendModsToSeparator: (ids: string[], separatorId: string) =>
    invoke<AppState>("send_mods_to_separator", { ids, separatorId }),
  rescanState: () => invoke<AppState>("rescan_state"),
  setSelection: (id: string, selection: Record<string, string[]>) => invoke<AppState>("set_selection", { id, selection }),
  updateMod: (
    id: string,
    patch: {
      name?: string;
      version?: string;
      notes?: string;
      category?: string;
      nexusModId?: number;
      excludedFiles?: string[];
      dllTargets?: Record<string, string>;
      forcedFiles?: Record<string, string>;
      forcedDirs?: Record<string, string>;
    },
  ) => invoke<AppState>("update_mod", { id, patch }),
  attachGenerated: (generatedId: string, baseId: string) => invoke<AppState>("attach_generated", { generatedId, baseId }),
  adoptGenerated: (path: string, baseId: string) => invoke<AppState>("adopt_generated", { path, baseId }),
  overwriteList: () => invoke<string[]>("overwrite_list"),
  overwriteImport: (paths: string[]) => invoke<AppState>("overwrite_import", { paths }),
  overwriteSync: (modId: string, path?: string | null) => invoke<AppState>("overwrite_sync", { modId, path: path ?? null }),
  overwriteCreateMod: (name: string) => invoke<AppState>("overwrite_create_mod", { name }),
  overwriteClear: () => invoke<AppState>("overwrite_clear"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  getConflicts: () => invoke<ConflictReport>("get_conflicts"),
  modDetails: (id: string) => invoke<ModDetails>("mod_details", { id }),
  readModFile: (id: string, path: string) => invoke<string>("read_mod_file", { id, path }),
  writeModFile: (id: string, path: string, content: string) => invoke<AppState>("write_mod_file", { id, path, content }),
  importUnmanaged: (files: string[]) => invoke<AddResult>("import_unmanaged", { files }),

  createProfile: (name: string, copyCurrent: boolean) => invoke<AppState>("create_profile", { name, copyCurrent }),
  renameProfile: (id: string, name: string) => invoke<AppState>("rename_profile", { id, name }),
  deleteProfile: (id: string) => invoke<AppState>("delete_profile", { id }),
  switchProfile: (id: string) => invoke<AppState>("switch_profile", { id }),

  getTweaks: () => invoke<TweakState>("get_tweaks"),
  setEngineIniProtection: (protect: boolean) => invoke<TweakState>("set_engine_ini_protection", { protect }),
  setTweaks: (changes: Record<string, string | null>) => invoke<TweakState>("set_tweaks", { changes }),
  restoreTweaks: () => invoke<TweakState>("restore_tweaks"),
  exportEngineIni: (path: string) => invoke<void>("export_engine_ini", { path }),
  importEngineIni: (path: string, replace: boolean) =>
    invoke<{ entries: number; state: TweakState }>("import_engine_ini", { path, replace }),

  setToolEnabled: (tool: "mcm", enabled: boolean) => invoke<AppState>("set_tool_enabled", { tool, enabled }),
  listSaves: () => invoke<{ dir: string | null; files: SaveFileInfo[] }>("list_saves"),
  readSave: (path: string) => invoke<SaveView>("read_save", { path }),
  writeSave: (path: string, edits: { pointer: string; value: unknown }[]) => invoke<SaveView>("write_save", { path, edits }),
  restoreSave: (path: string) => invoke<SaveView>("restore_save", { path }),
  getKeybinds: () => invoke<Binding[]>("get_keybinds"),
  rebindKey: (binding: Binding, key: string, modifiers: string[]) => invoke<Binding[]>("rebind_key", { binding, key, modifiers }),

  saveTool: (tool: Tool) => invoke<AppState>("save_tool", { tool }),
  removeTool: (id: string) => invoke<AppState>("remove_tool", { id }),

  nexusLogin: (key: string) => invoke<AppState>("nexus_login", { key }),
  nexusLogout: () => invoke<AppState>("nexus_logout"),
  checkUpdates: (id?: string | null) => invoke<AppState>("check_updates", { id: id ?? null }),
  nexusUpdateMod: (id: string) => invoke<void>("nexus_update_mod", { id }),
  handleNxm: (url: string) => invoke<void>("handle_nxm", { url }),
  getDownloads: () => invoke<Download[]>("get_downloads"),
  installDownload: (id: string) => invoke<void>("install_download", { id }),
  removeDownload: (id: string, deleteFile: boolean) => invoke<void>("remove_download", { id, deleteFile }),
};

export const NEXUS_GAME_URL = "https://www.nexusmods.com/stalker2heartofchornobyl";

export function nexusModUrl(modId: number) {
  return `${NEXUS_GAME_URL}/mods/${modId}`;
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}
