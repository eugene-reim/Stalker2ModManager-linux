// Browser-only preview of the UI with fake backend data (`npm run dev` outside Tauri).
// Also used to render the screenshots in docs/ (see scripts/screenshots.mjs).
// URL parameters: ?lang=en|ru  ?lutris  ?setup=steam|fail|fail-setup
// ?steamClient=notFound|stopped|runningOffline|runningOnline  ?steamDownloads
// ?steamOffline  ?steamMinimized
import { mockConvertFileSrc, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type {
  AppState,
  Binding,
  ConflictReport,
  LaunchTargetsDraft,
  ListEntry,
  ModDetails,
  ModView,
  RunView,
  SaveView,
  Settings,
  SteamClientState,
  SteamDownload,
  SteamLaunchChoice,
  Tool,
  TweakState,
} from "./types";

const params = new URLSearchParams(location.search);
const setupFixture = params.get("setup");
const steamClientParam = params.get("steamClient");
const mockSteamClient: SteamClientState = ["notFound", "stopped", "runningOffline", "runningOnline"].includes(
  steamClientParam ?? "",
)
  ? (steamClientParam as SteamClientState)
  : "stopped";
const mockSteamDownloads: SteamDownload[] = params.has("steamDownloads")
  ? [
      {
        appId: 440,
        name: "Team Fortress 2",
        state: "downloading",
        downloadedBytes: 1_572_864_000,
        totalBytes: 2_147_483_648,
      },
      { appId: 730, name: "Counter-Strike 2", state: "queued", downloadedBytes: 0, totalBytes: 4_294_967_296 },
    ]
  : [];
const langParam = (params.get("lang") ?? "").trim().toLowerCase();
const requestedLanguage = ["auto", "en", "ru"].includes(langParam) ? langParam : langParam ? "en" : null;
// Mirrors `persistence::normalize_language_value`: unknown values become English,
// so `?lang=de` reproduces the production result instead of the system language.
// Setup fixtures start with auto so the first-run language choice is exercised.
const mockLanguage = setupFixture !== null ? "auto" : (requestedLanguage ?? "en");
let protectEngineIni = true;
// Settings saved through the dev preview are session-local and override the
// values derived from URL parameters.
let settingsOverride: Partial<Settings> = {};
let mockRun: RunView = { kind: "none" };
const NEXUS = "stalker2heartofchornobyl";

function mockUiLanguage(): "en" | "ru" {
  const setting = settingsOverride.language ?? mockLanguage;
  if (setting === "ru") return "ru";
  if (setting === "en") return "en";
  const system = (navigator.languages?.[0] || navigator.language || "en").toLowerCase();
  return system.startsWith("ru") ? "ru" : "en";
}

let externalTools: Tool[] = [
  { id: "ini-editor", name: "INI-Editor", path: "C:\\Program Files\\Notepad++\\notepad++.exe", args: "-multiInst", workDir: null, hidden: false },
];
let nextToolId = 2;

const base = {
  summary: null,
  category: null,
  notes: "",
  installedAt: 1761400000,
  updatedAt: 1761400000,
  archiveName: null,
  nexus: null,
  pictureUrl: null,
  layout: { root: "", fomod: false, base: [], groups: [] },
  selection: {},
  excludedFiles: [],
  dllTargets: {},
  forcedFiles: {},
  forcedDirs: {},
  needsSetup: false,
  update: null,
  enabled: true,
  plan: { kinds: ["pak"], files: 1, covered: 0, fullyOverwritten: false, unmapped: [], forced: [], forcedDirs: [] },
  conflicts: { wins: 0, loses: 0 },
} satisfies Partial<ModView>;

// Fictional example mods.
let mods: ModView[] = [
  {
    ...base,
    id: "ue4ss",
    name: "UE4SS",
    version: "v3.0.1-1183",
    author: "UE4SS-RE",
    priority: 1,
    category: "Framework",
    summary: "Lua scripting framework for Unreal Engine – required by Lua mods.",
    plan: { kinds: ["binary"], files: 27, covered: 0, fullyOverwritten: false, unmapped: [], forced: [], forcedDirs: [] },
  },
  {
    ...base,
    id: "mcm",
    name: "Mod Configuration Menu",
    version: "2.0",
    author: "MCM team",
    priority: 2,
    category: "Framework",
    plan: { kinds: ["zoneKit"], files: 6, covered: 0, fullyOverwritten: false, unmapped: [], forced: [], forcedDirs: [] },
  },
  {
    ...base,
    id: "overhaul",
    name: "Zone Survival Overhaul",
    version: "3.2",
    author: "loner_dev",
    priority: 3,
    category: "Gameplay",
    archiveName: "Zone Survival Overhaul-410-3-2-1760000000.zip",
    nexus: { gameDomain: NEXUS, modId: 410, fileId: 1201 },
    summary: "Rebalances hunger, stamina, weight and trader prices for a slower, grittier survival experience.",
    plan: { kinds: ["pak"], files: 3, covered: 0, fullyOverwritten: false, unmapped: ["readme.txt"], forced: [], forcedDirs: [] },
    conflicts: { wins: 0, loses: 2 },
  },
  {
    ...base,
    id: "ballistics",
    name: "Realistic Ballistics",
    version: "1.8",
    author: "gunsmith",
    priority: 4,
    category: "Weapons",
    archiveName: "Realistic Ballistics-512-1-8-1759000000.7z",
    nexus: { gameDomain: NEXUS, modId: 512, fileId: 1333 },
    summary: "Bullet drop, penetration and damage values based on real ammunition data.",
    conflicts: { wins: 1, loses: 0 },
  },
  {
    ...base,
    id: "hud",
    name: "Clean PDA HUD",
    version: "2.0",
    author: "pda_dev",
    priority: 5,
    category: "UI",
    plan: { kinds: ["pak"], files: 3, covered: 0, fullyOverwritten: false, unmapped: [], forced: [], forcedDirs: [] },
    layout: {
      root: "CleanHUD",
      fomod: true,
      base: [],
      groups: [
        {
          id: "s0g0",
          name: "HUD style",
          step: "Appearance",
          kind: "exactlyOne",
          options: [
            {
              id: "s0g0o0",
              name: "Minimal",
              description: "Only compass and ammo counter. Everything else fades in when needed.",
              image: null,
              files: [],
              defaultSelected: false,
            },
            {
              id: "s0g0o1",
              name: "Classic",
              description: "All elements of the original HUD with a cleaner look.",
              image: null,
              files: [],
              defaultSelected: true,
            },
            {
              id: "s0g0o2",
              name: "Immersive",
              description: "No HUD at all – check your PDA.",
              image: null,
              files: [],
              defaultSelected: false,
            },
          ],
        },
        {
          id: "s0g1",
          name: "Extras",
          step: "Appearance",
          kind: "any",
          options: [
            {
              id: "s0g1o0",
              name: "Larger font",
              description: "Easier to read on 4K screens.",
              image: null,
              files: [],
              defaultSelected: false,
            },
            { id: "s0g1o1", name: "Colour-blind palette", description: "", image: null, files: [], defaultSelected: false },
          ],
        },
      ],
    },
  },
  {
    ...base,
    id: "weight",
    name: "Carry Weight Tweaks",
    version: null,
    author: null,
    priority: 6,
    archiveName: "Carry Weight Tweaks.zip",
    needsSetup: true,
    conflicts: { wins: 2, loses: 0 },
    layout: {
      root: "Carry Weight Tweaks",
      fomod: false,
      base: [],
      groups: [
        {
          id: "g0",
          name: "Variante",
          step: null,
          kind: "exactlyOne",
          options: [
            { id: "g0o0", name: "+50 kg", description: "", image: null, files: [], defaultSelected: true },
            { id: "g0o1", name: "+100 kg", description: "", image: null, files: [], defaultSelected: false },
            { id: "g0o2", name: "Unlimited", description: "", image: null, files: [], defaultSelected: false },
          ],
        },
      ],
    },
  },
  {
    ...base,
    id: "lua",
    name: "Quick Actions",
    version: "0.4",
    author: "scriptkid",
    priority: 7,
    category: "Utility",
    plan: { kinds: ["ue4ss"], files: 3, covered: 0, fullyOverwritten: false, unmapped: [], forced: [], forcedDirs: [] },
  },
  {
    ...base,
    id: "nightvision",
    name: "Better Night Vision",
    version: "1.1",
    author: "owl",
    priority: 8,
    enabled: false,
    update: { available: true, latestVersion: "1.2", latestFileId: 99, checkedAt: 0 },
  },
];

let entries: ListEntry[] = mods.map((m) => ({ kind: "mod", id: m.id, priority: m.priority }));
let lastSeparatorColor: string | null = null;

const SEPARATOR_SUFFIX = "_separator";

function normalizeMockHexColor(value: string): string | null {
  const trimmed = value.trim();
  if (!/^#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?$/.test(trimmed)) return null;
  return trimmed.toLowerCase();
}

function sanitizeFolderComponent(input: string): string {
  let cleaned = "";
  for (const ch of input) {
    const code = ch.codePointAt(0) ?? 0;
    const invalid = /[/\\<>:"|?*]/.test(ch) || code < 0x20 || code === 0x7f;
    if (!invalid) cleaned += ch;
  }
  let name = cleaned.trim();
  while (name.endsWith(".") || name.endsWith(" ")) name = name.slice(0, -1);
  if (!name || name === "." || name === "..") return "mod";
  return name;
}

function separatorFolderName(display: string): string {
  return `${sanitizeFolderComponent(display)}${SEPARATOR_SUFFIX}`;
}

function modFolderName(display: string): string {
  let name = sanitizeFolderComponent(display);
  if (name.endsWith(SEPARATOR_SUFFIX)) name += "_mod";
  if (name.toLowerCase().startsWith(".s2mm-")) name = `_${name.replace(/^\.+/, "")}`;
  return name;
}

function uniqueModFolderName(base: string, taken: Set<string>): string {
  const lower = new Set([...taken].map((name) => name.toLowerCase()));
  if (!lower.has(base.toLowerCase())) return base;
  let index = 2;
  while (lower.has(`${base} (${index})`.toLowerCase())) index++;
  return `${base} (${index})`;
}

function separatorDisplayName(id: string): string {
  return id.endsWith(SEPARATOR_SUFFIX) ? id.slice(0, -SEPARATOR_SUFFIX.length) : id;
}

function separatorNameError(name: string): string | null {
  if (!name.trim()) {
    return mockUiLanguage() === "ru"
      ? "Имя разделителя не должно быть пустым"
      : "Separator name must not be empty";
  }
  return null;
}

function separatorFolderError(display: string): string {
  return mockUiLanguage() === "ru"
    ? `Недопустимое имя разделителя: ${display}`
    : `Invalid separator name: ${display}`;
}

function separatorExistsError(id: string): string {
  return mockUiLanguage() === "ru" ? `Разделитель не найден: ${id}` : `Separator not found: ${id}`;
}

function separatorDuplicateError(folder: string): string {
  return mockUiLanguage() === "ru"
    ? `Папка библиотеки с именем «${folder}» уже существует`
    : `A library folder named “${folder}” already exists`;
}

function separatorColorError(color: string): string {
  return mockUiLanguage() === "ru"
    ? `Недопустимый цвет разделителя: ${color}`
    : `Invalid separator color: ${color}`;
}

function withEntryPriorities(list: ListEntry[]): ListEntry[] {
  return list.map((entry, index) => ({ ...entry, priority: index + 1 }));
}

function syncModsFromEntries() {
  const order = entries
    .filter((entry): entry is Extract<ListEntry, { kind: "mod" }> => entry.kind === "mod")
    .map((entry) => entry.id);
  const priorityById = new Map(entries.map((entry, index) => [entry.id, index + 1]));
  const byId = new Map(mods.map((m) => [m.id, m]));
  mods = order
    .map((id) => {
      const found = byId.get(id);
      return found ? { ...found, priority: priorityById.get(id) ?? found.priority } : null;
    })
    .filter((m): m is ModView => m !== null);
}

const mockSteamPath = "C:\\Program Files (x86)\\Steam\\steamapps\\common\\S.T.A.L.K.E.R. 2 Heart of Chornobyl";
const mockGamePath = params.has("lutris") ? "/home/stalker/Games/stalker2" : mockSteamPath;
const mockProtonPath = "/home/stalker/.local/share/Steam/compatibilitytools.d/GE-Proton";
const mockSteamPrefix = "/home/stalker/.local/share/Steam/steamapps/compatdata/1643320/pfx";
const mockSteamSuggestion = { exe: "Stalker2.exe", prefix: mockSteamPrefix, runner: mockProtonPath };
let mockSetupComplete = false;
let setupPathOverride: string | null = null;
const awaitingSetup = () => setupFixture !== null && !mockSetupComplete;
const defaultProfile = params.has("lutris")
  ? null
  : {
      root: mockGamePath,
      exe: "Stalker2.exe",
      prefix: mockSteamPrefix,
      runner: mockProtonPath,
      title: null,
      workDir: null,
      hidden: false,
      lutrisId: null,
    };

const state = (): AppState => {
  const waiting = awaitingSetup();
  const activePath = setupPathOverride ?? mockGamePath;
  const platform = settingsOverride.platform ?? (params.has("lutris") ? "gog" : "steam");
  const gameProfile = waiting ? null : (settingsOverride.gameProfile ?? defaultProfile);
  const overrideSettings = settingsOverride as Partial<Settings>;
  const snapshot: AppState = {
    recoveryWarnings: params.has("recovery")
      ? [mockUiLanguage() === "ru" ? "Мод восстановлен из библиотеки (отключён)." : "Mod recovered from the library (disabled)."]
      : [],
    steamClient: mockSteamClient,
    settings: {
      gamePath: waiting ? null : activePath,
      platform,
      configDir: null,
      launchArgs: "",
      gameProfile,
      addPSuffix: true,
      preserveStructure: true,
      nexusApiKey: null,
      nxmHandler: false,
      nxmPrevious: null,
      autoInstallDownloads: true,
      checkUpdatesOnStart: true,
      libraryDir: null,
      mangohud: {
        enabled: false,
        fps: true,
        frameTiming: true,
        low1Percent: true,
        low01Percent: false,
        frameCount: false,
        refreshRate: false,
        gpuStats: true,
        gpuTemp: true,
        gpuJunctionTemp: false,
        gpuCoreClock: false,
        gpuMemClock: false,
        gpuPower: false,
        gpuFan: false,
        cpuStats: true,
        cpuTemp: false,
        cpuMhz: false,
        cpuPower: false,
        coreLoad: false,
        coreBars: false,
        vram: false,
        ram: false,
        swap: false,
        procmem: false,
        gpuName: false,
        vulkanDriver: false,
        wine: false,
        engineVersion: false,
        throttlingStatus: false,
        time: false,
        battery: false,
        resolution: false,
        position: "top-left",
        fontSize: 24,
        backgroundAlpha: 0.5,
        compact: false,
        horizontal: false,
        textOutline: false,
        fpsLimit: 0,
        extra: "",
      },
      language: mockLanguage,
      ...settingsOverride,
      collapsibleSeparators: overrideSettings.collapsibleSeparators ?? true,
      separatorSummary: overrideSettings.separatorSummary ?? true,
      separatorScrollbarColors: overrideSettings.separatorScrollbarColors ?? true,
      modScrollbarMarks: overrideSettings.modScrollbarMarks ?? true,
      lastSeparatorColor,
      protectEngineIni,
      steamAutoStartOffline: overrideSettings.steamAutoStartOffline ?? params.has("steamOffline"),
      steamStartMinimized: overrideSettings.steamStartMinimized ?? params.has("steamMinimized"),
    },
    game: waiting
      ? null
      : {
          path: activePath,
          platform,
          valid: true,
          binariesDir: "Stalker2/Binaries/Win64",
          modsDir: "Stalker2/Content/Paks/~mods",
          ue4ssModsDir: "Stalker2/Binaries/Win64/ue4ss/Mods",
          ue4ssInstalled: true,
          exe: params.has("lutris") ? `${activePath}/Stalker2.exe` : "Stalker2.exe",
          configDir: "C:\\Users\\stalker\\AppData\\Local\\Stalker2\\Saved\\Config\\Windows",
          build: "26123434",
        },
    detected: waiting ? [{ path: mockSteamPath, platform: "steam" }] : [],
    mods,
    entries: withEntryPriorities(entries),
    profiles: [
      { id: "Default", name: "Default" },
      { id: "Hardcore run", name: "Hardcore run" },
    ],
    activeProfile: "Default",
    unmanaged: [],
    overwrite: [],
    dllConflicts: [],
    nexusUser: null,
    nexusEnabled: false,
    dataDir: "C:\\Users\\stalker\\AppData\\Roaming\\de.s2mm.stalker2modmanager",
    libraryDir: "C:\\Users\\stalker\\AppData\\Roaming\\de.s2mm.stalker2modmanager\\mods",
    appVersion: "0.1.0",
    isLinux: params.has("lutris"),
    conflictErrors: 0,
    tools: {
      mcm: { modId: "mcm", enabled: true, version: "2.0" },
    },
    externalTools,
    run: mockRun,
    launchIssue:
      params.has("lutris") && !gameProfile
        ? mockUiLanguage() === "ru"
          ? "Настройте профиль Proton в настройках запуска."
          : "Set up a Proton profile in Launch settings."
        : null,
    asiLoader: params.has("asiMissing") ? null : "dsound.dll",
    asiPlugins: params.has("asiMissing") ? 2 : 0,
  };
  return snapshot;
};

const CFG = "Stalker2/Content/GameLite/GameData";
const conflicts: ConflictReport = {
  pairs: [
    {
      winner: "weight",
      loser: "overhaul",
      count: 2,
      items: [`${CFG}/ObjPrototypes/GeneralNPCObjPrototypes.cfg`, `${CFG}/ObjPrototypes.cfg`],
      kind: "asset",
    },
    { winner: "ballistics", loser: "overhaul", count: 1, items: [`${CFG}/ItemPrototypes/WeaponPrototypes.cfg`], kind: "asset" },
  ],
  errors: [],
  perMod: {},
};

const details: ModDetails = {
  files: [
    {
      logical: "ZoneSurvival_P.pak",
      target: "Stalker2/Content/Paks/~mods/003_zone-survival-overhaul_ZoneSurvival_P.pak",
      kind: "pak",
      size: 2_481_213,
      excluded: false,
      rootDll: false,
      injectionName: null,
      injectionOptions: [],
    },
    {
      logical: "ZoneSurvival_P.utoc",
      target: "Stalker2/Content/Paks/~mods/003_zone-survival-overhaul_ZoneSurvival_P.utoc",
      kind: "pak",
      size: 18_211,
      excluded: false,
      rootDll: false,
      injectionName: null,
      injectionOptions: [],
    },
    {
      logical: "ZoneSurvival_P.ucas",
      target: "Stalker2/Content/Paks/~mods/003_zone-survival-overhaul_ZoneSurvival_P.ucas",
      kind: "pak",
      size: 9_884_102,
      excluded: false,
      rootDll: false,
      injectionName: null,
      injectionOptions: [],
    },
  ],
  unmapped: [
    {
      logical: "Organized Stalker Data/README.txt",
      target: "Stalker2/Organized Stalker Data/README.txt",
      forced: false,
    },
    {
      logical: "Organized Stalker Data/Configs/Gameplay.cfg",
      target: "Stalker2/Organized Stalker Data/Configs/Gameplay.cfg",
      forced: false,
    },
  ],
  unmappedDirs: [
    {
      logical: "Organized Stalker Data",
      target: "Stalker2/Organized Stalker Data",
      forced: false,
      exists: false,
    },
    {
      logical: "Organized Stalker Data/Configs",
      target: "Stalker2/Organized Stalker Data/Configs",
      forced: false,
      exists: false,
    },
  ],
  paks: [
    {
      file: "ZoneSurvival_P.pak",
      assets: [
        `${CFG}/ObjPrototypes.cfg`,
        `${CFG}/ObjPrototypes/GeneralNPCObjPrototypes.cfg`,
        `${CFG}/ItemPrototypes/WeaponPrototypes.cfg`,
        `${CFG}/Stamina.cfg`,
      ],
      error: null,
    },
  ],
  configFiles: ["QuickActions/Scripts/config.lua"],
  size: 12_383_526,
};

const tweaks: TweakState = {
  configDir: "C:\\Users\\stalker\\AppData\\Local\\Stalker2\\Saved\\Config\\Windows",
  engineIniExists: true,
  backupExists: true,
  readOnly: false,
  values: {
    "r.SceneColorFringeQuality": "0",
    "r.Tonemapper.Quality": "1",
    "r.Streaming.PoolSize": "6000",
    "r.Tonemapper.Sharpen": "0.6",
    "D3D12.PSO.DiskCache": "1",
  },
};

const keybinds: Binding[] = [
  {
    id: "1",
    source: "ue4ss",
    modId: "lua",
    modName: "Quick Actions",
    enabled: true,
    file: "QuickActions/Scripts/main.lua",
    line: 14,
    action: "toggleFlashlightMode",
    key: "L",
    modifiers: ["ALT"],
    style: "ue4ss",
    editable: true,
  },
  {
    id: "2",
    source: "ue4ss",
    modId: "lua",
    modName: "Quick Actions",
    enabled: true,
    file: "QuickActions/Scripts/main.lua",
    line: 22,
    action: "quickHeal",
    key: "F5",
    modifiers: [],
    style: "ue4ss",
    editable: true,
  },
  {
    id: "3",
    source: "config",
    modId: "hud",
    modName: "Clean PDA HUD",
    enabled: true,
    file: "CleanHUD/config.ini",
    line: 3,
    action: "ToggleHudKey",
    key: "Insert",
    modifiers: [],
    style: "plain",
    editable: true,
  },
  {
    id: "4",
    source: "mcm",
    modId: null,
    modName: "Mod Configuration Menu",
    enabled: true,
    file: "x.sav",
    line: 0,
    action: "Open menu",
    key: "B",
    modifiers: [],
    style: "/p",
    editable: true,
  },
  {
    id: "5",
    source: "mcm",
    modId: null,
    modName: "Zone Survival Overhaul",
    enabled: true,
    file: "x.sav",
    line: 0,
    action: "Show needs",
    key: "NumPadOne",
    modifiers: [],
    style: "/q",
    editable: true,
  },
  {
    id: "g1",
    source: "game",
    modId: null,
    modName: "Stalker 2 (default)",
    enabled: true,
    file: null,
    line: 0,
    action: "Quick save",
    key: "F5",
    modifiers: [],
    style: "ue4ss",
    editable: false,
  },
  {
    id: "g2",
    source: "game",
    modId: null,
    modName: "Stalker 2 (default)",
    enabled: true,
    file: null,
    line: 0,
    action: "Crouch",
    key: "C",
    modifiers: [],
    style: "ue4ss",
    editable: false,
  },
];

const save: SaveView = {
  saveType: "/Game/MCM/SG_MCM_Settings.SG_MCM_Settings_C",
  leaves: [
    { pointer: "/a", path: ["Mods", "Zone Survival Overhaul"], label: "Hunger rate", kind: "float", value: 1.25 },
    { pointer: "/b", path: ["Mods", "Zone Survival Overhaul"], label: "Realistic sleep", kind: "bool", value: true },
    { pointer: "/c", path: ["Mods", "Zone Survival Overhaul"], label: "Show needs", kind: "key", value: "NumPadOne" },
    { pointer: "/d", path: ["Mods", "Clean PDA HUD"], label: "Show compass", kind: "bool", value: true },
    { pointer: "/e", path: ["Mods", "Clean PDA HUD"], label: "HUD opacity (%)", kind: "int", value: 80 },
    { pointer: "/f", path: ["Mods", "Clean PDA HUD"], label: "Fade out in combat", kind: "bool", value: false },
  ],
};

/** Mirrors the backend: a selected folder target wins over the default file target. */
function deriveTargetFromDirs(logical: string, dirs: Record<string, string>): string | null {
  let best: string | null = null;
  for (const dir of Object.keys(dirs)) {
    if (!dirs[dir]) continue;
    if (logical.startsWith(`${dir}/`) && (best === null || dir.length > best.length)) best = dir;
  }
  return best === null ? null : `${dirs[best]}/${logical.slice(best.length + 1)}`;
}

export function install() {
  mockWindows("main");
  mockConvertFileSrc("windows");
  mockIPC((cmd, args) => {
    const a = args as Record<string, unknown>;
    switch (cmd) {
      case "get_conflicts":
        return conflicts;
      case "mod_details":
        return details;
      case "get_tweaks":
      case "set_tweaks":
        return tweaks;
      case "set_engine_ini_protection":
        if (params.has("failProtection")) throw new Error("Could not change file permissions");
        protectEngineIni = a.protect as boolean;
        tweaks.readOnly = protectEngineIni;
        if (params.has("failProtectionSave")) throw new Error("Could not save state; recovery snapshot retained");
        return tweaks;
      case "get_downloads":
        return [];
      case "save_settings":
        settingsOverride = { ...settingsOverride, ...(a.settings as Partial<Settings>) };
        return state();
      case "get_keybinds":
        return keybinds;
      case "save_tool": {
        const tool = a.tool as Tool;
        const id = tool.id.trim() || `tool-${nextToolId++}`;
        const name =
          tool.name.trim() ||
          tool.path
            .split(/[\\/]/)
            .pop()
            ?.replace(/\.[^.]+$/, "") ||
          "Tool";
        const saved: Tool = {
          ...tool,
          id,
          name,
          workDir: tool.workDir?.trim() || null,
          hidden: tool.hidden ?? false,
        };
        externalTools = externalTools.some((entry) => entry.id === id)
          ? externalTools.map((entry) => (entry.id === id ? saved : entry))
          : [...externalTools, saved];
        return state();
      }
      case "remove_tool":
        externalTools = externalTools.filter((entry) => entry.id !== a.id);
        return state();
      case "steam_launch_check":
        return {
          client: mockSteamClient,
          downloads:
            mockSteamClient === "runningOnline" || mockSteamClient === "runningOffline"
              ? mockSteamDownloads
              : [],
        };
      case "run_game": {
        const steamChoice = (a.steamChoice as SteamLaunchChoice | null) ?? "auto";
        const current = state();
        if (
          current.game?.platform === "steam" &&
          current.settings.steamAutoStartOffline &&
          current.steamClient === "runningOnline" &&
          steamChoice === "auto"
        ) {
          throw new Error(
            mockUiLanguage() === "ru"
              ? "Steam запущен в обычном режиме. Закройте Steam, чтобы S2MM запустил его в офлайн-режиме, или отключите автозапуск Steam в офлайн-режиме."
              : "Steam is running online. Close Steam to let S2MM start it offline, or disable Steam auto offline mode.",
          );
        }
        mockRun = {
          kind: "owned",
          label: "Stalker 2",
          startedAt: Math.floor(Date.now() / 1000),
          owned: true,
          runKind: "game",
          toolId: null,
          pid: 4242,
          alive: true,
        };
        return state();
      }
      case "run_tool": {
        const tool = externalTools.find((entry) => entry.id === a.id);
        mockRun = {
          kind: "owned",
          label: tool?.name ?? "Tool",
          startedAt: Math.floor(Date.now() / 1000),
          owned: true,
          runKind: "tool",
          toolId: tool?.id ?? null,
          pid: 4243,
          alive: true,
        };
        return state();
      }
      case "stop_run":
        mockRun = { kind: "none" };
        return state();
      case "mangohud_installed":
        return true;
      case "list_saves":
        return {
          dir: "C:\\Users\\stalker\\AppData\\Local\\Stalker2\\Saved\\SaveGames",
          files: [{ name: "MCM_Settings.sav", path: "x.sav", size: 4096, modified: 1761400000, isMcm: true }],
        };
      case "read_save":
        return save;
      case "detect_games":
        return awaitingSetup() ? [{ path: mockSteamPath, platform: "steam" }] : [];
      case "setup_steam_profile":
        if (setupFixture === "fail" || setupFixture === "fail-setup") {
          throw new Error(
            mockUiLanguage() === "ru"
              ? "Не удалось сохранить настройки Steam."
              : "Could not save the Steam launch profile.",
          );
        }
        mockSetupComplete = true;
        setupPathOverride = mockGamePath;
        settingsOverride.gameProfile = {
          root: mockGamePath,
          ...mockSteamSuggestion,
          title: null,
          workDir: null,
          hidden: false,
          lutrisId: null,
        };
        return state();
      case "set_game_path":
        mockSetupComplete = true;
        setupPathOverride = a.path as string;
        settingsOverride = {
          ...settingsOverride,
          gamePath: a.path as string,
          platform: (a.platform as Settings["platform"] | null) ?? "unknown",
          gameProfile: null,
        };
        return state();
      case "detect_proton_runners":
        return [mockProtonPath];
      case "save_launch_profile": {
        const previous = settingsOverride.gameProfile;
        const keep = previous?.root === mockGamePath;
        settingsOverride.gameProfile = {
          root: mockGamePath,
          exe: a.exe as string,
          prefix: a.prefix as string,
          runner: a.runner as string,
          title: keep ? previous.title : null,
          workDir: keep ? previous.workDir : null,
          hidden: keep ? previous.hidden : false,
          lutrisId: previous?.lutrisId ?? null,
        };
        return state();
      }
      case "import_launch_profile": {
        const previous = settingsOverride.gameProfile;
        const keep = previous?.root === mockGamePath;
        settingsOverride.gameProfile = {
          root: mockGamePath,
          exe: `${mockGamePath}/Stalker2.exe`,
          prefix: "/home/stalker/Games/prefix",
          runner: mockProtonPath,
          title: keep ? previous.title : null,
          workDir: keep ? previous.workDir : null,
          hidden: keep ? previous.hidden : false,
          lutrisId: Number(a.id),
        };
        return state();
      }
      case "save_launch_targets": {
        const draft = a.draft as LaunchTargetsDraft;
        const current = settingsOverride.gameProfile ?? defaultProfile;
        if (!current) throw new Error("Set up a Proton profile in Launch settings.");
        settingsOverride.gameProfile = {
          ...current,
          exe: draft.game.exe.trim(),
          title: draft.game.name.trim() || null,
          workDir: draft.game.workDir?.trim() || null,
          hidden: draft.game.hidden,
        };
        settingsOverride.launchArgs = draft.game.args.trim();
        externalTools = draft.tools.map((tool) => {
          const id = tool.id.trim() || `tool-${nextToolId++}`;
          const name =
            tool.name.trim() ||
            tool.path
              .split(/[\\/]/)
              .pop()
              ?.replace(/\.[^.]+$/, "") ||
            "Tool";
          return {
            id,
            name,
            path: tool.path.trim(),
            args: tool.args.trim(),
            workDir: tool.workDir?.trim() || null,
            hidden: tool.hidden,
          };
        });
        return state();
      }
      case "launch_icons":
        return {};
      case "detect_lutris_games":
        return {
          games: [
            {
              id: 7,
              slug: "stalker-2-heart-of-chornobyl",
              name: "S.T.A.L.K.E.R. 2: Heart of Chornobyl",
              runner: "wine",
              directory: "/home/stalker/Games/stalker2",
              flatpak: false,
            },
          ],
          matchedId: 7,
        };
      case "read_mod_file":
        return "-- Quick Actions configuration\nreturn {\n  healKey = Key.F5,\n  flashlightKey = Key.L,\n  healAmount = 25,\n}\n";
      case "third_party_notices":
        return "# Third-party notices\n\n(generated at build time)";
      case "set_enabled":
        mods = mods.map((m) => ((a.ids as string[]).includes(m.id) ? { ...m, enabled: a.enabled as boolean } : m));
        return state();
      case "remove_mod": {
        const id = a.id as string;
        mods = mods.filter((m) => m.id !== id);
        entries = entries.filter((entry) => !(entry.kind === "mod" && entry.id === id));
        syncModsFromEntries();
        return state();
      }
      case "remove_mods": {
        const ids = new Set(a.ids as string[]);
        mods = mods.filter((m) => !ids.has(m.id));
        entries = entries.filter((entry) => !(entry.kind === "mod" && ids.has(entry.id)));
        syncModsFromEntries();
        return state();
      }
      case "reorder_entries": {
        const ids = a.ids as string[];
        const ordered: ListEntry[] = [];
        for (const id of ids) {
          const found = entries.find((entry) => entry.id === id);
          if (found && !ordered.some((entry) => entry.id === id)) ordered.push(found);
        }
        for (const entry of entries) {
          if (!ordered.some((existing) => existing.id === entry.id)) ordered.push(entry);
        }
        entries = ordered;
        syncModsFromEntries();
        return state();
      }
      case "create_separator": {
        const rawName = a.name as string;
        const nameEmpty = separatorNameError(rawName);
        if (nameEmpty) throw new Error(nameEmpty);
        const display = rawName.trim();
        const id = separatorFolderName(display);
        if (id.toLowerCase().startsWith(".s2mm-")) throw new Error(separatorFolderError(display));
        if (entries.some((entry) => entry.id.toLowerCase() === id.toLowerCase())) {
          throw new Error(separatorDuplicateError(id));
        }
        const color = lastSeparatorColor ? normalizeMockHexColor(lastSeparatorColor) : null;
        const aboveId = (a.aboveId as string | null) ?? null;
        const at = aboveId ? entries.findIndex((entry) => entry.id === aboveId) : -1;
        const separator: ListEntry = {
          kind: "separator",
          id,
          name: separatorDisplayName(id),
          color,
          collapsed: false,
          priority: (at >= 0 ? at : entries.length) + 1,
        };
        const next = [...entries];
        if (at >= 0) next.splice(at, 0, separator);
        else next.push(separator);
        entries = withEntryPriorities(next);
        syncModsFromEntries();
        return state();
      }
      case "rename_separator": {
        const id = a.id as string;
        const current = entries.find((entry) => entry.kind === "separator" && entry.id === id);
        if (!current || current.kind !== "separator") throw new Error(separatorExistsError(id));
        const rawName = a.name as string;
        const nameEmpty = separatorNameError(rawName);
        if (nameEmpty) throw new Error(nameEmpty);
        const display = rawName.trim();
        const newId = separatorFolderName(display);
        if (newId.toLowerCase().startsWith(".s2mm-")) throw new Error(separatorFolderError(display));
        if (
          entries.some(
            (entry) =>
              entry.id.toLowerCase() !== id.toLowerCase() &&
              entry.id.toLowerCase() === newId.toLowerCase(),
          )
        ) {
          throw new Error(separatorDuplicateError(newId));
        }
        if (newId === id) return state();
        entries = entries.map((entry) =>
          entry.kind === "separator" && entry.id === id
            ? { ...entry, id: newId, name: separatorDisplayName(newId) }
            : entry,
        );
        return state();
      }
      case "remove_separator": {
        const id = a.id as string;
        const exists = entries.some((entry) => entry.kind === "separator" && entry.id === id);
        if (!exists || !id.endsWith(SEPARATOR_SUFFIX)) throw new Error(separatorExistsError(id));
        entries = entries.filter((entry) => !(entry.kind === "separator" && entry.id === id));
        syncModsFromEntries();
        return state();
      }
      case "set_separator_color": {
        const id = a.id as string;
        const exists = entries.some((entry) => entry.kind === "separator" && entry.id === id);
        if (!exists) throw new Error(separatorExistsError(id));
        const raw = a.color as string | null | undefined;
        const color = raw == null ? null : normalizeMockHexColor(raw);
        if (raw != null && color === null) throw new Error(separatorColorError(raw));
        entries = entries.map((entry) =>
          entry.kind === "separator" && entry.id === id ? { ...entry, color } : entry,
        );
        lastSeparatorColor = color;
        return state();
      }
      case "set_collapsed": {
        const ids = new Set(a.ids as string[]);
        entries = entries.map((entry) =>
          entry.kind === "separator" && ids.has(entry.id)
            ? { ...entry, collapsed: a.collapsed as boolean }
            : entry,
        );
        return state();
      }
      case "send_mods_to_separator": {
        const separatorId = a.separatorId as string;
        const targetExists = entries.some((entry) => entry.kind === "separator" && entry.id === separatorId);
        if (!targetExists) throw new Error(separatorExistsError(separatorId));
        const ids = new Set((a.ids as string[]).filter((id) => id !== separatorId));
        const moved = entries.filter((entry) => ids.has(entry.id));
        if (moved.length === 0) return state();
        const movedIds = new Set(moved.map((entry) => entry.id));
        const remaining = entries.filter((entry) => !movedIds.has(entry.id));
        const targetIndex = remaining.findIndex((entry) => entry.kind === "separator" && entry.id === separatorId);
        const nextSeparator = remaining.findIndex(
          (entry, index) => index > targetIndex && entry.kind === "separator",
        );
        const insertAt = nextSeparator >= 0 ? nextSeparator : remaining.length;
        remaining.splice(insertAt, 0, ...moved);
        entries = remaining;
        syncModsFromEntries();
        return state();
      }
      case "rescan_state":
        return state();
      case "update_mod": {
        const patch = a.patch as {
          name?: string;
          version?: string;
          category?: string;
          nexusModId?: number;
          forcedFiles?: Record<string, string>;
          forcedDirs?: Record<string, string>;
        };
        const id = a.id as string;
        const current = mods.find((m) => m.id === id);
        if (!current) return state();
        const displayName = patch.name?.trim();
        let targetId = id;
        if (displayName) {
          const taken = new Set(entries.filter((entry) => entry.id !== id).map((entry) => entry.id));
          const newId = uniqueModFolderName(modFolderName(displayName), taken);
          if (newId !== id) {
            entries = entries.map((entry) =>
              entry.kind === "mod" && entry.id === id ? { ...entry, id: newId } : entry,
            );
            mods = mods.map((m) => {
              if (m.id === id) return { ...m, id: newId, name: newId };
              if (m.generatedFrom === id) return { ...m, generatedFrom: newId };
              return m;
            });
          } else {
            mods = mods.map((m) => (m.id === id ? { ...m, name: newId } : m));
          }
          targetId = newId;
        }
        mods = mods.map((m) => {
          if (m.id !== targetId) return m;
          let next = { ...m };
          if (patch.version !== undefined) next.version = patch.version.trim() ? patch.version : null;
          if (patch.category !== undefined) next.category = patch.category.trim() ? patch.category : null;
          if (patch.nexusModId !== undefined) {
            next.nexus =
              patch.nexusModId > 0 ? { gameDomain: NEXUS, modId: patch.nexusModId, fileId: null } : null;
            next.update = null;
          }
          return next;
        });
        const updated = mods.find((m) => m.id === targetId);
        if (updated && (patch.forcedFiles || patch.forcedDirs)) {
          const forcedFiles = patch.forcedFiles ?? updated.forcedFiles;
          const forcedDirs = patch.forcedDirs ?? updated.forcedDirs;
          mods = mods.map((m) =>
            m.id === targetId
              ? {
                  ...m,
                  forcedFiles,
                  forcedDirs,
                  plan: {
                    ...m.plan,
                    forced: Object.keys(forcedFiles),
                    forcedDirs: Object.keys(forcedDirs),
                    unmapped: m.plan.unmapped.filter((logical) => !(logical in forcedFiles)),
                  },
                }
              : m,
          );
          details.unmappedDirs = details.unmappedDirs.map((row) =>
            row.logical in forcedDirs
              ? { ...row, target: forcedDirs[row.logical], forced: true }
              : { ...row, target: `Stalker2/${row.logical}`, forced: false },
          );
          details.unmapped = details.unmapped.map((row) => {
            const folderTarget = deriveTargetFromDirs(row.logical, forcedDirs);
            const explicit = row.logical in forcedFiles ? forcedFiles[row.logical] : null;
            return {
              ...row,
              target: explicit || folderTarget || `Stalker2/${row.logical}`,
              forced: row.logical in forcedFiles,
            };
          });
        }
        return state();
      }
      case "reinstall_from_download":
        return state();
      default:
        if (cmd.startsWith("plugin:")) return 1;
        return state();
    }
  });
}
