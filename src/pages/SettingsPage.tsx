import { useEffect, useRef, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ExternalLink, FolderOpen, FolderSearch, KeyRound, LogOut } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Field, Input, Panel, PageHeader, SectionTitle, TextButton, Toggle, platformLabel } from "../components/ui";
import { Select } from "../components/Select";
import { AboutSection } from "../components/About";
import { MangoHudPanel } from "../components/MangoHudPanel";
import { SteamPanel, type SteamSettingField } from "../components/SteamPanel";
import type { AppState, DetectedInstall, LaunchProfile, LutrisGame, Settings } from "../types";
import { LANGUAGES, t } from "../i18n";
import { createSettingsSaveQueue } from "./settings-save-queue.mjs";
import { launchArgsButtonDisabled, syncLaunchArgs } from "./settings-launch-args.mjs";

function Row({ label, desc, children }: { label: string; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-6">
      <div className="min-w-0 flex-1">
        <div className="type-ui-label-strong">{label}</div>
        {desc && <div className="mt-0.5 type-ui-caption text-text-secondary">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

export function SettingsPage() {
  const { state, run, setState, toast } = useStore();
  const [key, setKey] = useState("");
  const [detected, setDetected] = useState<DetectedInstall[]>([]);
  const savedArgs = state?.settings.launchArgs ?? "";
  const [args, setArgs] = useState(savedArgs);
  const syncedSavedArgs = useRef(savedArgs);
  const [configDir, setConfigDir] = useState(state?.settings.configDir ?? "");
  const [lutrisGames, setLutrisGames] = useState<LutrisGame[]>([]);
  const [lutrisLoading, setLutrisLoading] = useState(false);
  const [lutrisError, setLutrisError] = useState<string | null>(null);
  const [lutrisId, setLutrisId] = useState("");
  const [protonRunners, setProtonRunners] = useState<string[]>([]);
  const [launchProfile, setLaunchProfile] = useState<LaunchProfile>({ exe: "", prefix: "", runner: "" });
  const saveQueue = useRef<ReturnType<typeof createSettingsSaveQueue<Settings, AppState>> | null>(null);
  if (!saveQueue.current) {
    saveQueue.current = createSettingsSaveQueue<Settings, AppState>({
      initialSettings: state?.settings ?? null,
      save: (nextSettings) => run(() => api.saveSettings(nextSettings)),
      onSaved: (next) => setState(next),
    });
  }
  const queue = saveQueue.current;
  const selectedProfile = state?.settings.gameProfile;
  const savedProfile = selectedProfile?.root === state?.game?.path ? selectedProfile : null;
  const savedExe = savedProfile?.exe ?? state?.game?.exe ?? "";
  const savedPrefix = savedProfile?.prefix ?? "";
  const savedRunner = savedProfile?.runner ?? "";

  useEffect(() => {
    setLaunchProfile({ exe: savedExe, prefix: savedPrefix, runner: savedRunner });
  }, [savedExe, savedPrefix, savedRunner]);

  useEffect(() => {
    const next = syncLaunchArgs(args, syncedSavedArgs.current, savedArgs);
    syncedSavedArgs.current = next.syncedSavedArgs;
    if (next.args !== args) setArgs(next.args);
  }, [args, savedArgs]);

  useEffect(() => {
    api
      .detectProtonRunners()
      .then(setProtonRunners)
      .catch(() => {});
  }, []);

  const loadLutris = async () => {
    setLutrisLoading(true);
    try {
      const discovery = await api.detectLutrisGames(state?.settings.gamePath ?? null);
      setLutrisGames(discovery.games);
      const current = savedProfile?.lutrisId;
      const selected = discovery.games.some((game) => game.id === current) ? current : discovery.matchedId;
      setLutrisId(selected != null ? String(selected) : "");
      setLutrisError(discovery.games.length ? null : t("settings.launch.lutrisNotFound"));
    } catch (e) {
      setLutrisGames([]);
      setLutrisId("");
      setLutrisError(String(e));
    } finally {
      setLutrisLoading(false);
    }
  };

  useEffect(() => {
    api
      .detectGames()
      .then(setDetected)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (state) queue.setLatest(state.settings);
  }, [state, queue]);

  if (!state) return null;
  const s = state.settings;
  const game = state.game;
  const customLibrary = !!s.libraryDir;

  const save = (patch: Partial<Settings> | ((base: Settings) => Settings)): Promise<boolean> => {
    return queue.save(patch, s);
  };

  const browseGame = async () => {
    const dir = await open({ directory: true, title: t("setup.choose.folderTitle") });
    if (typeof dir === "string") {
      const next = await run(() => api.setGamePath(dir), { success: t("settings.toast.gamePathChanged") });
      if (next) setState(next);
    }
  };

  const browseProfilePath = async (field: keyof LaunchProfile, label: string) => {
    const path = await open({ directory: field !== "exe", title: label });
    if (typeof path === "string") setLaunchProfile((profile) => ({ ...profile, [field]: path }));
  };

  const changeLibrary = async () => {
    const dir = await open({ directory: true, title: t("settings.data.chooseLibrary") });
    if (typeof dir !== "string") return;
    const next = await run(() => api.setModLibrary(dir), {
      busy: t("settings.data.movingLibrary"),
      success: t("settings.data.libraryMoved"),
    });
    if (next) setState(next);
  };

  const resetLibrary = async () => {
    const next = await run(() => api.setModLibrary(null), {
      busy: t("settings.data.movingLibrary"),
      success: t("settings.data.libraryMoved"),
    });
    if (next) setState(next);
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-7 pb-16">
        <PageHeader title={t("settings.title")} />

        <section className="mt-8">
          <SectionTitle>{t("settings.section.language")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <Row label={t("settings.language.label")} desc={t("settings.language.hint")}>
              <Select
                align="end"
                ariaLabel={t("settings.section.language")}
                value={s.language}
                onChange={(value) => save({ language: value })}
                options={[{ value: "auto", label: t("common.label.auto") }, ...LANGUAGES.map((l) => ({ value: l.id, label: l.label }))]}
              />
            </Row>
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.game")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <Field label={t("settings.game.folder")}>
              <div className="flex gap-2">
                <Input readOnly value={game?.path ?? ""} className="font-mono" />
                <Button icon={<FolderSearch size={15} />} onClick={browseGame}>
                  {t("common.action.change")}
                </Button>
                <Button
                  variant="ghost"
                  icon={<FolderOpen size={15} />}
                  onClick={() => run(() => api.openLocation("game"))}
                  aria-label={t("shell.topbar.openGameFolder")}
                />
              </div>
            </Field>
            {detected.filter((d) => d.path.toLowerCase() !== game?.path.toLowerCase()).length > 0 && (
              <div className="type-ui-caption text-text-secondary">
                {t("settings.game.otherInstalls")}{" "}
                {detected
                  .filter((d) => d.path.toLowerCase() !== game?.path.toLowerCase())
                  .map((d) => (
                    <TextButton
                      key={d.path}
                      size="sm"
                      className="mr-3"
                      onClick={async () => {
                        const next = await run(() => api.setGamePath(d.path, d.platform));
                        if (next) setState(next);
                      }}
                    >
                      {t(platformLabel[d.platform])} ({d.path})
                    </TextButton>
                  ))}
              </div>
            )}
            <Row label={t("settings.game.platform")} desc={t("settings.game.platformHint")}>
              <Select
                align="end"
                ariaLabel={t("settings.game.platform")}
                value={s.platform}
                onChange={(value) => save({ platform: value as Settings["platform"] })}
                options={Object.entries(platformLabel).map(([key, label]) => ({
                  value: key,
                  label: key === "unknown" ? t("common.label.auto") : t(label),
                }))}
              />
            </Row>
            {game && (
              <dl className="grid grid-cols-[150px_1fr] gap-x-3 gap-y-1.5 type-ui-caption">
                <dt className="text-text-tertiary">{t("settings.game.modsFolder")}</dt>
                <dd className="type-mono-code-path text-text-secondary">{game.modsDir}</dd>
                <dt className="text-text-tertiary">UE4SS</dt>
                <dd className="text-text-secondary">
                  {game.ue4ssInstalled ? t("settings.game.ue4ssInstalled", { dir: game.ue4ssModsDir }) : t("settings.game.ue4ssMissing")}
                </dd>
                {game.build && (
                  <>
                    <dt className="text-text-tertiary">{t("settings.game.steamBuild")}</dt>
                    <dd className="type-mono-code-path text-text-secondary">{game.build}</dd>
                  </>
                )}
              </dl>
            )}
            <Field label={t("settings.game.configDir")} hint={t("settings.game.configDirHint", { dir: game?.configDir ?? "–" })}>
              <div className="flex gap-2">
                <Input
                  value={configDir}
                  onChange={(e) => setConfigDir(e.target.value)}
                  placeholder={t("common.label.auto")}
                  className="font-mono"
                />
                <Button disabled={configDir === (s.configDir ?? "")} onClick={() => save({ configDir: configDir.trim() || null })}>
                  {t("common.action.accept")}
                </Button>
              </div>
            </Field>
          </Panel>
        </section>

        <section className="mt-8" id="launch-settings">
          <SectionTitle>{t("settings.section.launch")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <>
              {state.launchIssue && <p className="type-ui-body text-text-secondary">{state.launchIssue}</p>}
              {(
                [
                  { field: "exe", label: t("settings.launch.profileExe") },
                  { field: "prefix", label: t("settings.launch.profilePrefix"), hint: t("settings.launch.profilePrefixHint") },
                  { field: "runner", label: t("settings.launch.profileRunner"), hint: t("settings.launch.profileRunnerHint") },
                ] as const
              ).map(({ field, label, ...info }) => (
                <Field key={field} label={label} hint={"hint" in info ? info.hint : undefined}>
                  <div className="flex gap-2">
                    <Input
                      aria-label={label}
                      value={launchProfile[field]}
                      onChange={(e) => setLaunchProfile({ ...launchProfile, [field]: e.target.value })}
                      list={field === "runner" ? "proton-runners" : undefined}
                      className="min-w-0 flex-1 font-mono"
                    />
                    <Button icon={<FolderOpen size={15} />} onClick={() => browseProfilePath(field, label)}>
                      {t("common.action.select")}
                    </Button>
                  </div>
                </Field>
              ))}
              <datalist id="proton-runners">
                {protonRunners.map((path) => (
                  <option key={path} value={path} />
                ))}
              </datalist>
              <Button
                disabled={!game?.valid || Object.values(launchProfile).some((path) => !path.trim())}
                onClick={async () => {
                  const { exe, prefix, runner } = launchProfile;
                  const next = await run(() => api.saveLaunchProfile({ exe: exe.trim(), prefix: prefix.trim(), runner: runner.trim() }));
                  if (next) setState(next);
                }}
              >
                {t("settings.launch.saveProfile")}
              </Button>
              <Row label={t("settings.launch.lutrisGame")} desc={lutrisError ?? t("settings.launch.lutrisHint")}>
                <Button size="sm" disabled={!game?.valid || lutrisLoading} onClick={loadLutris}>
                  {lutrisLoading ? t("settings.launch.searching") : t("settings.launch.findLutris")}
                </Button>
              </Row>
              {lutrisGames.length > 0 && (
                <div className="flex items-center gap-2">
                  <Select
                    className="min-w-0 flex-1"
                    ariaLabel={t("settings.launch.lutrisGame")}
                    value={lutrisId}
                    onChange={setLutrisId}
                    placeholder={t("settings.launch.chooseGame")}
                    options={lutrisGames.map((entry) => ({
                      value: String(entry.id),
                      label: `${entry.name}${entry.runner ? ` (${entry.runner})` : ""}`,
                    }))}
                  />
                  <Button
                    disabled={!lutrisId}
                    onClick={async () => {
                      const next = await run(() => api.importLaunchProfile(Number(lutrisId)));
                      if (next) setState(next);
                    }}
                  >
                    {t(savedProfile?.lutrisId === Number(lutrisId) ? "settings.launch.reimport" : "settings.launch.import")}
                  </Button>
                </div>
              )}
            </>
            <Field label={t("settings.launch.args")} hint={t("settings.launch.argsHint")}>
              <div className="flex gap-2">
                <Input value={args} onChange={(e) => setArgs(e.target.value)} className="font-mono" />
                <Button disabled={launchArgsButtonDisabled(args, s.launchArgs)} onClick={() => save({ launchArgs: args })}>
                  {t("common.action.accept")}
                </Button>
              </div>
            </Field>
          </Panel>
        </section>

        {game?.platform === "steam" && (
          <section className="mt-8">
            <SectionTitle>{t("settings.section.steam")}</SectionTitle>
            <Panel className="space-y-5 px-5! py-5!">
              <SteamPanel
                variant="settings"
                client={state.steamClient}
                settings={s}
                onToggle={(field: SteamSettingField, value) =>
                  save(field === "steamAutoStartOffline" ? { steamAutoStartOffline: value } : { steamStartMinimized: value })
                }
              />
            </Panel>
          </section>
        )}

        <section className="mt-8">
          <SectionTitle>{t("settings.section.mangohud")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <MangoHudPanel
              settings={s.mangohud}
              onSave={(patch) =>
                save((base) => ({ ...base, mangohud: { ...base.mangohud, ...patch } }))
              }
            />
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.installation")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <Row label={t("settings.install.preserve")} desc={t("settings.install.preserveHint")}>
              <Toggle
                label={t("settings.install.preserveToggle")}
                checked={s.preserveStructure}
                onChange={(v) => save({ preserveStructure: v })}
              />
            </Row>
            {!s.preserveStructure && (
              <Row label={t("settings.install.pSuffix")} desc={t("settings.install.pSuffixHint")}>
                <Toggle label={t("settings.install.pSuffixToggle")} checked={s.addPSuffix} onChange={(v) => save({ addPSuffix: v })} />
              </Row>
            )}
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.modList")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <Row label={t("settings.modList.collapsible")} desc={t("settings.modList.collapsibleHint")}>
              <Toggle
                label={t("settings.modList.collapsibleToggle")}
                checked={s.collapsibleSeparators}
                onChange={(v) => save({ collapsibleSeparators: v })}
              />
            </Row>
            <Row label={t("settings.modList.summary")} desc={t("settings.modList.summaryHint")}>
              <Toggle
                label={t("settings.modList.summaryToggle")}
                checked={s.separatorSummary}
                onChange={(v) => save({ separatorSummary: v })}
              />
            </Row>
            <Row label={t("settings.modList.scrollbarColors")} desc={t("settings.modList.scrollbarColorsHint")}>
              <Toggle
                label={t("settings.modList.scrollbarColorsToggle")}
                checked={s.separatorScrollbarColors}
                onChange={(v) => save({ separatorScrollbarColors: v })}
              />
            </Row>
            <Row label={t("settings.modList.scrollbarMarks")} desc={t("settings.modList.scrollbarMarksHint")}>
              <Toggle
                label={t("settings.modList.scrollbarMarksToggle")}
                checked={s.modScrollbarMarks}
                onChange={(v) => save({ modScrollbarMarks: v })}
              />
            </Row>
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.nexus")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            {!state.nexusEnabled ? (
              <p className="type-ui-body text-text-secondary">{t("settings.nexus.disabled")}</p>
            ) : (
              <>
                {state.nexusUser || s.nexusApiKey ? (
                  <Row
                    label={
                      state.nexusUser ? t("settings.nexus.connectedAs", { name: state.nexusUser.name }) : t("settings.nexus.apiKeySaved")
                    }
                    desc={
                      state.nexusUser
                        ? state.nexusUser.isPremium
                          ? t("settings.nexus.premium")
                          : t("settings.nexus.free")
                        : t("settings.nexus.keyPending")
                    }
                  >
                    <Button
                      variant="ghost"
                      icon={<LogOut size={15} />}
                      onClick={async () => {
                        const next = await run(() => api.nexusLogout());
                        if (next) setState(next);
                      }}
                    >
                      {t("common.action.signOut")}
                    </Button>
                  </Row>
                ) : (
                  <Field
                    label={t("settings.nexus.apiKeyLabel")}
                    hint={
                      <>
                        <TextButton
                          size="sm"
                          onClick={() => run(() => api.openUrl("https://www.nexusmods.com/users/myaccount?tab=api%20access"))}
                        >
                          {t("settings.nexus.apiKeyLink")} <ExternalLink size={11} className="inline" />
                        </TextButton>{" "}
                        {t("settings.nexus.apiKeyHint")}
                      </>
                    }
                  >
                    <div className="flex gap-2">
                      <Input
                        type="password"
                        value={key}
                        onChange={(e) => setKey(e.target.value)}
                        placeholder={t("settings.nexus.apiKeyPlaceholder")}
                        className="font-mono"
                      />
                      <Button
                        variant="primary"
                        icon={<KeyRound size={15} />}
                        disabled={key.trim().length < 10}
                        onClick={async () => {
                          const next = await run(() => api.nexusLogin(key), { busy: t("settings.nexus.checkingKey") });
                          if (next) {
                            setState(next);
                            setKey("");
                            toast("success", t("settings.nexus.connectedToast", { name: next.nexusUser?.name ?? "" }));
                          }
                        }}
                      >
                        {t("settings.nexus.connect")}
                      </Button>
                    </div>
                  </Field>
                )}
                <Row label={t("settings.nexus.nxmLabel")} desc={t("settings.nexus.nxmHint")}>
                  <Toggle label={t("settings.nexus.nxmToggle")} checked={s.nxmHandler} onChange={(v) => save({ nxmHandler: v })} />
                </Row>
                <Row label={t("settings.nexus.autoInstall")}>
                  <Toggle
                    label={t("settings.nexus.autoInstallToggle")}
                    checked={s.autoInstallDownloads}
                    onChange={(v) => save({ autoInstallDownloads: v })}
                  />
                </Row>
                <Row label={t("settings.nexus.checkOnStart")}>
                  <Toggle
                    label={t("settings.nexus.checkOnStartToggle")}
                    checked={s.checkUpdatesOnStart}
                    onChange={(v) => save({ checkUpdatesOnStart: v })}
                  />
                </Row>
              </>
            )}
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.data")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <Row label={t("settings.data.folder")} desc={<span className="break-all type-mono-code-path">{state.dataDir}</span>}>
              <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("data"))}>
                {t("common.action.open")}
              </Button>
            </Row>
            <Row
              label={t("settings.data.library")}
              desc={
                <span className="break-all type-mono-code-path">
                  {state.libraryDir}
                  {!customLibrary && <span className="text-text-tertiary"> · {t("common.label.default")}</span>}
                </span>
              }
            >
              <div className="flex items-center gap-2">
                <Button icon={<FolderSearch size={15} />} onClick={changeLibrary}>
                  {t("common.action.change")}
                </Button>
                <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("library"))}>
                  {t("common.action.open")}
                </Button>
                {customLibrary && (
                  <Button variant="ghost" onClick={resetLibrary}>
                    {t("common.label.default")}
                  </Button>
                )}
              </div>
            </Row>
            <p className="type-ui-caption text-text-tertiary">{t("settings.data.libraryHint")}</p>
            <p className="type-ui-caption text-text-tertiary">
              {t("settings.data.portableBefore")} <code className="type-mono-code-path">portable.txt</code> {t("settings.data.portableAfter")}
            </p>
          </Panel>
        </section>

        <section className="mt-8">
          <SectionTitle>{t("settings.section.about")}</SectionTitle>
          <Panel className="space-y-5 px-5! py-5!">
            <AboutSection />
          </Panel>
        </section>
      </div>
    </div>
  );
}
