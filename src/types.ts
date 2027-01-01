export type Platform = "steam" | "gamePass" | "gog" | "epic" | "unknown";
export type TargetKind = "pak" | "zoneKit" | "ue4ss" | "binary" | "asi" | "gameFile";
export type GroupKind = "exactlyOne" | "atMostOne" | "atLeastOne" | "any" | "all";

export interface LaunchProfile {
  exe: string;
  prefix: string;
  runner: string;
}

export interface SavedLaunchProfile extends LaunchProfile {
  root: string;
  title: string | null;
  workDir: string | null;
  hidden: boolean;
  lutrisId: number | null;
}

export interface Settings {
  gamePath: string | null;
  platform: Platform;
  configDir: string | null;
  launchArgs: string;
  gameProfile: SavedLaunchProfile | null;
  addPSuffix: boolean;
  preserveStructure: boolean;
  nexusApiKey: string | null;
  nxmHandler: boolean;
  nxmPrevious: string | null;
  autoInstallDownloads: boolean;
  checkUpdatesOnStart: boolean;
  libraryDir: string | null;
  language: string;
  protectEngineIni: boolean;
  collapsibleSeparators: boolean;
  separatorSummary: boolean;
  separatorScrollbarColors: boolean;
  modScrollbarMarks: boolean;
  lastSeparatorColor: string | null;
  mangohud: MangoHudSettings;
  steamAutoStartOffline: boolean;
  steamStartMinimized: boolean;
}

export type ListEntry =
  | { kind: "mod"; id: string; priority: number }
  | { kind: "separator"; id: string; name: string; color: string | null; collapsed: boolean; priority: number };

export interface MangoHudSettings {
  enabled: boolean;
  fps: boolean;
  frameTiming: boolean;
  low1Percent: boolean;
  low01Percent: boolean;
  frameCount: boolean;
  refreshRate: boolean;
  gpuStats: boolean;
  gpuTemp: boolean;
  gpuJunctionTemp: boolean;
  gpuCoreClock: boolean;
  gpuMemClock: boolean;
  gpuPower: boolean;
  gpuFan: boolean;
  cpuStats: boolean;
  cpuTemp: boolean;
  cpuMhz: boolean;
  cpuPower: boolean;
  coreLoad: boolean;
  coreBars: boolean;
  vram: boolean;
  ram: boolean;
  swap: boolean;
  procmem: boolean;
  gpuName: boolean;
  vulkanDriver: boolean;
  wine: boolean;
  engineVersion: boolean;
  throttlingStatus: boolean;
  time: boolean;
  battery: boolean;
  resolution: boolean;
  position: string;
  fontSize: number;
  backgroundAlpha: number;
  compact: boolean;
  horizontal: boolean;
  textOutline: boolean;
  fpsLimit: number;
  extra: string;
}

export interface ToolMod {
  modId: string | null;
  enabled: boolean;
  version: string | null;
}

export interface Tool {
  id: string;
  name: string;
  path: string;
  args: string;
  workDir: string | null;
  hidden: boolean;
}

export interface GameLaunchTargetDraft {
  name: string;
  exe: string;
  workDir: string | null;
  args: string;
  hidden: boolean;
}

export interface ToolLaunchTargetDraft {
  id: string;
  name: string;
  path: string;
  args: string;
  workDir: string | null;
  hidden: boolean;
}

export interface LaunchTargetsDraft {
  game: GameLaunchTargetDraft;
  tools: ToolLaunchTargetDraft[];
}

export interface ToolsView {
  mcm: ToolMod;
}

export interface Binding {
  id: string;
  source: "ue4ss" | "config" | "mcm" | "game";
  modId: string | null;
  modName: string;
  enabled: boolean;
  file: string | null;
  line: number;
  action: string;
  key: string;
  modifiers: string[];
  style: string;
  editable: boolean;
}

export interface SaveFileInfo {
  name: string;
  path: string;
  size: number;
  modified: number;
  isMcm: boolean;
}

export interface SaveLeaf {
  pointer: string;
  path: string[];
  label: string;
  kind: "bool" | "int" | "float" | "string" | "key";
  value: boolean | number | string;
}

export interface SaveView {
  saveType: string;
  leaves: SaveLeaf[];
}

export interface GameInfo {
  path: string;
  platform: Platform;
  valid: boolean;
  binariesDir: string;
  modsDir: string;
  ue4ssModsDir: string;
  ue4ssInstalled: boolean;
  exe: string | null;
  configDir: string | null;
  build: string | null;
}

export interface DetectedInstall {
  path: string;
  platform: Platform;
}

export interface SteamSetupSuggestion {
  exe: string;
  prefix: string;
  runner: string;
}

export interface LutrisGame {
  id: number;
  slug: string;
  name: string;
  runner: string;
  directory: string | null;
  flatpak: boolean;
}

export interface LutrisDiscovery {
  games: LutrisGame[];
  matchedId: number | null;
}

export interface FileMap {
  src: string;
  dest: string;
  priority: number;
}

export interface ModOption {
  id: string;
  name: string;
  description: string;
  image: string | null;
  files: FileMap[];
  defaultSelected: boolean;
}

export interface OptionGroup {
  id: string;
  name: string;
  step: string | null;
  kind: GroupKind;
  options: ModOption[];
}

export interface ModLayout {
  root: string;
  fomod: boolean;
  base: FileMap[];
  groups: OptionGroup[];
}

export interface NexusRef {
  gameDomain: string;
  modId: number;
  fileId: number | null;
}

export interface UpdateInfo {
  available: boolean;
  latestVersion: string | null;
  latestFileId: number | null;
  checkedAt: number;
}

export interface ModView {
  id: string;
  name: string;
  version: string | null;
  author: string | null;
  summary: string | null;
  category: string | null;
  notes: string;
  installedAt: number;
  updatedAt: number;
  archiveName: string | null;
  nexus: NexusRef | null;
  pictureUrl: string | null;
  layout: ModLayout;
  selection: Record<string, string[]>;
  excludedFiles: string[];
  dllTargets: Record<string, string>;
  forcedFiles: Record<string, string>;
  forcedDirs: Record<string, string>;
  generatedFrom?: string | null;
  fixedTargets?: Record<string, string>;
  needsSetup: boolean;
  update: UpdateInfo | null;
  enabled: boolean;
  priority: number;
  plan: {
    kinds: TargetKind[];
    files: number;
    covered: number;
    fullyOverwritten: boolean;
    unmapped: string[];
    forced: string[];
    forcedDirs: string[];
  };
  conflicts: { wins: number; loses: number };
}

export interface NexusUser {
  name: string;
  isPremium: boolean;
  profileUrl: string | null;
}

export interface DllConflict {
  file: string;
  winner: string;
  loser: string;
}

export type SteamClientState = "notFound" | "stopped" | "runningOffline" | "runningOnline";

export type SteamLaunchChoice = "auto" | "restartOffline" | "continueOnline";

export type SteamDownloadState = "downloading" | "queued";

export interface SteamDownload {
  appId: number;
  name: string;
  state: SteamDownloadState;
  downloadedBytes: number;
  totalBytes: number;
}

export interface SteamLaunchCheck {
  client: SteamClientState;
  downloads: SteamDownload[];
}

export interface AppState {
  launchIssue: string | null;
  recoveryWarnings: string[];
  settings: Settings;
  steamClient: SteamClientState;
  game: GameInfo | null;
  detected: DetectedInstall[];
  mods: ModView[];
  entries: ListEntry[];
  profiles: { id: string; name: string }[];
  activeProfile: string;
  unmanaged: string[];
  overwrite: string[];
  dllConflicts: DllConflict[];
  nexusUser: NexusUser | null;
  nexusEnabled: boolean;
  dataDir: string;
  libraryDir: string;
  appVersion: string;
  isLinux: boolean;
  conflictErrors: number;
  tools: ToolsView;
  externalTools: Tool[];
  run: RunView;
  asiLoader: string | null;
  asiPlugins: number;
}

export type RunKind = "game" | "tool";

export type RunView =
  | { kind: "none" }
  | {
      kind: "owned";
      label: string;
      startedAt: number;
      owned: boolean;
      runKind: RunKind;
      toolId: string | null;
      pid: number | null;
      alive: boolean;
    }
  | { kind: "external"; label: string };

export interface ConflictPair {
  winner: string;
  loser: string;
  count: number;
  items: string[];
  kind: "asset" | "file";
}

export interface ConflictReport {
  pairs: ConflictPair[];
  errors: { modId: string; file: string; error: string }[];
  perMod: Record<string, { wins: number; loses: number }>;
}

export interface ModDetails {
  files: {
    logical: string;
    target: string;
    kind: TargetKind;
    size: number;
    excluded: boolean;
    rootDll: boolean;
    injectionName: string | null;
    injectionOptions: string[];
  }[];
  unmapped: { logical: string; target: string; forced: boolean; exists?: boolean }[];
  unmappedDirs: { logical: string; target: string; forced: boolean; exists?: boolean }[];
  paks: { file: string; assets: string[]; error: string | null }[];
  configFiles: string[];
  size: number;
}

export interface TweakState {
  configDir: string | null;
  engineIniExists: boolean;
  backupExists: boolean;
  readOnly: boolean;
  values: Record<string, string>;
}

export interface Download {
  id: string;
  fileName: string;
  modId: number;
  fileId: number;
  modName: string | null;
  version: string | null;
  received: number;
  total: number | null;
  state: "running" | "done" | "failed" | "installed";
  error: string | null;
  path: string;
  startedAt: number;
}
