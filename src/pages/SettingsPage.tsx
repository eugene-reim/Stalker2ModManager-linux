import { useEffect, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Download, ExternalLink, FileArchive, FolderOpen, FolderSearch, KeyRound, LogOut, ShieldAlert } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Field, Input, Toggle, platformLabel } from "../components/ui";
import { VanillaDialog } from "../components/VanillaDialog";
import { AboutSection } from "../components/About";
import { Ue4ssSignatureWarning, installCustomUe4ss } from "../components/Ue4ssSignatureWarning";
import type { DetectedInstall, LutrisDiscovery, LutrisGame, Settings } from "../types";
import { LANGUAGES, t, tp } from "../i18n";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="label-caps mb-3 text-[15px] text-muted">{title}</h2>
      <div className="space-y-5 rounded-lg border border-line bg-panel px-5 py-5">{children}</div>
    </section>
  );
}

function Row({ label, desc, children }: { label: string; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-6">
      <div className="min-w-0 flex-1">
        <div className="text-sm font-medium">{label}</div>
        {desc && <div className="mt-0.5 text-xs leading-relaxed text-muted">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

const selectCls = "h-9 rounded-md border border-line-strong bg-bg pl-2.5 pr-8 text-sm text-text focus:border-accent focus:outline-none";

export function SettingsPage() {
  const { state, run, setState, toast } = useStore();
  const [key, setKey] = useState("");
  const [detected, setDetected] = useState<DetectedInstall[]>([]);
  const [args, setArgs] = useState(state?.settings.launchArgs ?? "");
  const [configDir, setConfigDir] = useState(state?.settings.configDir ?? "");
  const [port, setPort] = useState(String(state?.settings.mapPort ?? 27420));
  const [vanilla, setVanilla] = useState(false);
  const [lutrisGames, setLutrisGames] = useState<LutrisGame[]>([]);
  const [lutrisLoading, setLutrisLoading] = useState(false);
  const [lutrisError, setLutrisError] = useState<string | null>(null);
  const [manualLutrisId, setManualLutrisId] = useState(state?.settings.lutrisId != null ? String(state.settings.lutrisId) : "");

  const loadLutris = async () => {
    setLutrisLoading(true);
    try {
      const discovery = await api.detectLutrisGames(state?.settings.gamePath ?? null);
      setLutrisGames(discovery.games);
      setLutrisError(null);
      return discovery;
    } catch (e) {
      setLutrisGames([]);
      setLutrisError(String(e));
      return { games: [], matchedId: null } as LutrisDiscovery;
    } finally {
      setLutrisLoading(false);
    }
  };

  useEffect(() => {
    if (state?.isLinux && state.settings.launchMethod === "lutris") void loadLutris();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state?.isLinux, state?.settings.launchMethod]);

  useEffect(() => {
    api
      .detectGames()
      .then(setDetected)
      .catch(() => {});
  }, []);

  if (!state) return null;
  const s = state.settings;
  const game = state.game;
  const customLibrary = !!s.libraryDir;

  const save = async (patch: Partial<Settings>) => {
    const next = await run(() => api.saveSettings({ ...s, ...patch }));
    if (next) setState(next);
    return next;
  };

  const browseGame = async () => {
    const dir = await open({ directory: true, title: t("setup.choose.folderTitle") });
    if (typeof dir === "string") {
      const next = await run(() => api.setGamePath(dir), { success: t("settings.toast.gamePathChanged") });
      if (next) setState(next);
    }
  };

  const detectLutris = async () => {
    const discovery = await loadLutris();
    const matchedId = discovery.matchedId;
    const matched = matchedId != null ? discovery.games.find((g) => g.id === matchedId) : undefined;
    if (matched) {
      const next = await save({ lutrisId: matched.id });
      if (next) toast("success", t("settings.launch.lutrisSelected", { name: matched.name }));
    } else {
      toast("error", t("settings.launch.noLutrisEntry"));
    }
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
        <h1 className="font-display text-3xl font-semibold tracking-wide">{t("settings.title")}</h1>

        <Section title={t("settings.section.language")}>
          <Row label={t("settings.language.label")} desc={t("settings.language.hint")}>
            <select
              className={selectCls}
              value={s.language}
              onChange={(e) => save({ language: e.target.value })}
              aria-label={t("settings.section.language")}
            >
              <option value="auto">{t("common.label.auto")}</option>
              {LANGUAGES.map((l) => (
                <option key={l.id} value={l.id}>
                  {l.label}
                </option>
              ))}
            </select>
          </Row>
        </Section>

        <Section title={t("settings.section.game")}>
          <Field label={t("settings.game.folder")}>
            <div className="flex gap-2">
              <Input readOnly value={game?.path ?? ""} className="font-mono text-xs" />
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
            <div className="text-xs text-muted">
              {t("settings.game.otherInstalls")}{" "}
              {detected
                .filter((d) => d.path.toLowerCase() !== game?.path.toLowerCase())
                .map((d) => (
                  <button
                    key={d.path}
                    className="mr-3 text-accent hover:underline"
                    onClick={async () => {
                      const next = await run(() => api.setGamePath(d.path, d.platform));
                      if (next) setState(next);
                    }}
                  >
                    {t(platformLabel[d.platform])} ({d.path})
                  </button>
                ))}
            </div>
          )}
          <Row label={t("settings.game.platform")} desc={t("settings.game.platformHint")}>
            <select className={selectCls} value={s.platform} onChange={(e) => save({ platform: e.target.value as Settings["platform"] })}>
              {Object.entries(platformLabel).map(([k, v]) => (
                <option key={k} value={k}>
                  {k === "unknown" ? t("common.label.auto") : t(v)}
                </option>
              ))}
            </select>
          </Row>
          {game && (
            <dl className="grid grid-cols-[150px_1fr] gap-x-3 gap-y-1.5 text-xs">
              <dt className="text-dim">{t("settings.game.modsFolder")}</dt>
              <dd className="font-mono text-muted">{game.modsDir}</dd>
              <dt className="text-dim">UE4SS</dt>
              <dd className="text-muted">
                {game.ue4ssInstalled ? t("settings.game.ue4ssInstalled", { dir: game.ue4ssModsDir }) : t("settings.game.ue4ssMissing")}
              </dd>
              {game.build && (
                <>
                  <dt className="text-dim">{t("settings.game.steamBuild")}</dt>
                  <dd className="font-mono text-muted">{game.build}</dd>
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
                className="font-mono text-xs"
              />
              <Button disabled={configDir === (s.configDir ?? "")} onClick={() => save({ configDir: configDir.trim() || null })}>
                {t("common.action.accept")}
              </Button>
            </div>
          </Field>
        </Section>

        <Section title={t("settings.section.launch")}>
          <Row label={t("settings.launch.method")} desc={t("settings.launch.methodHint")}>
            <select
              className={selectCls}
              value={s.launchMethod}
              onChange={(e) => save({ launchMethod: e.target.value as Settings["launchMethod"] })}
            >
              <option value="auto">{t("common.label.auto")}</option>
              <option value="steam">{t("settings.launch.steam")}</option>
              <option value="direct">{t("settings.launch.direct")}</option>
              {state.isLinux && <option value="lutris">{t("settings.launch.lutris")}</option>}
            </select>
          </Row>
          {s.launchMethod === "lutris" && state.isLinux && (
            <>
              <Row label={t("settings.launch.lutrisGame")} desc={t("settings.launch.lutrisHint")}>
                <div className="flex items-center gap-2">
                  <select
                    className={selectCls}
                    value={s.lutrisId ?? ""}
                    onChange={(e) => save({ lutrisId: e.target.value ? Number(e.target.value) : null })}
                  >
                    <option value="">{t("settings.launch.chooseGame")}</option>
                    {s.lutrisId != null && !lutrisGames.some((g) => g.id === s.lutrisId) && (
                      <option value={s.lutrisId}>{t("settings.launch.savedId", { id: s.lutrisId })}</option>
                    )}
                    {lutrisGames.map((g) => (
                      <option key={g.id} value={g.id}>
                        {g.name}
                        {g.runner ? ` (${g.runner})` : ""}
                      </option>
                    ))}
                  </select>
                  <Button size="sm" disabled={lutrisLoading} onClick={detectLutris}>
                    {lutrisLoading ? t("settings.launch.searching") : t("settings.launch.detect")}
                  </Button>
                </div>
              </Row>
              {!lutrisLoading && lutrisGames.length === 0 && (
                <Field label={t("settings.launch.manualId")} hint={lutrisError ?? t("settings.launch.lutrisNotFound")}>
                  <div className="flex gap-2">
                    <Input
                      value={manualLutrisId}
                      onChange={(e) => setManualLutrisId(e.target.value.replace(/\D/g, ""))}
                      inputMode="numeric"
                      className="w-32 font-mono text-xs"
                    />
                    <Button
                      disabled={!manualLutrisId || Number(manualLutrisId) === s.lutrisId}
                      onClick={() => save({ lutrisId: manualLutrisId ? Number(manualLutrisId) : null })}
                    >
                      {t("common.action.accept")}
                    </Button>
                  </div>
                </Field>
              )}
            </>
          )}
          {s.launchMethod === "lutris" && state.isLinux && (
            <Row label={t("settings.launch.manageOverrides")} desc={t("settings.launch.manageOverridesHint")}>
              <Toggle
                label={t("settings.launch.manageOverrides")}
                checked={s.manageLutrisOverrides}
                onChange={(v) => save({ manageLutrisOverrides: v })}
              />
            </Row>
          )}
          <Field
            label={t("settings.launch.args")}
            hint={s.launchMethod === "lutris" ? t("settings.launch.argsLutrisHint") : t("settings.launch.argsHint")}
          >
            <div className="flex gap-2">
              <Input
                value={args}
                onChange={(e) => setArgs(e.target.value)}
                disabled={s.launchMethod === "lutris"}
                className="font-mono text-xs"
              />
              <Button disabled={s.launchMethod === "lutris" || args === s.launchArgs} onClick={() => save({ launchArgs: args })}>
                {t("common.action.accept")}
              </Button>
            </div>
          </Field>
        </Section>

        <Section title={t("settings.section.installation")}>
          <Row label={t("settings.install.hardlinks")} desc={t("settings.install.hardlinksHint")}>
            <Toggle label={t("settings.install.hardlinks")} checked={s.useHardlinks} onChange={(v) => save({ useHardlinks: v })} />
          </Row>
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
        </Section>

        <Section title={t("settings.section.ue4ss")}>
          <Ue4ssSignatureWarning />
          <Row
            label={t("settings.ue4ss.title")}
            desc={
              state.tools.ue4ss.modId
                ? t("settings.ue4ss.managed", {
                    v: state.tools.ue4ss.version ? ` · ${state.tools.ue4ss.version}` : "",
                  })
                : state.tools.ue4ssInGame
                  ? t("settings.ue4ss.manualFound")
                  : t("settings.ue4ss.description")
            }
          >
            <div className="flex items-center gap-3">
              <Button
                size="sm"
                icon={<Download size={14} />}
                onClick={async () => {
                  const next = await run(() => api.ue4ssInstall(), {
                    busy: t("common.state.downloadingUe4ss"),
                    success: t("settings.ue4ss.installedToast"),
                  });
                  if (next) setState(next);
                }}
              >
                {state.tools.ue4ss.modId ? t("common.action.refresh") : t("settings.ue4ss.install")}
              </Button>
              <Button
                size="sm"
                icon={<FileArchive size={14} />}
                title={t("settings.ue4ss.customTooltip")}
                onClick={async () => {
                  const next = await installCustomUe4ss(run);
                  if (next) setState(next);
                }}
              >
                {t("settings.ue4ss.customFile")}
              </Button>
              {state.tools.ue4ss.modId && (
                <Toggle
                  label={t("settings.ue4ss.enabled")}
                  checked={state.tools.ue4ss.enabled}
                  onChange={async (v) => {
                    const next = await run(() => api.setToolEnabled("ue4ss", v));
                    if (next) setState(next);
                  }}
                />
              )}
            </div>
          </Row>
          <Field label={t("settings.ue4ss.portLabel")} hint={t("settings.ue4ss.portHint")}>
            <div className="flex gap-2">
              <Input
                value={port}
                onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
                inputMode="numeric"
                className="w-32 font-mono text-xs"
              />
              <Button
                disabled={!port || Number(port) === s.mapPort || Number(port) < 1024 || Number(port) > 65535}
                onClick={() => save({ mapPort: Number(port) })}
              >
                {t("common.action.accept")}
              </Button>
            </div>
          </Field>
        </Section>

        <Section title={t("settings.section.nexus")}>
          {!state.nexusEnabled ? (
            <p className="text-[13px] leading-relaxed text-muted">{t("settings.nexus.disabled")}</p>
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
                      <button
                        className="text-accent hover:underline"
                        onClick={() => run(() => api.openUrl("https://www.nexusmods.com/users/myaccount?tab=api%20access"))}
                      >
                        {t("settings.nexus.apiKeyLink")} <ExternalLink size={11} className="inline" />
                      </button>{" "}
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
                      className="font-mono text-xs"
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
        </Section>

        <Section title={t("settings.section.data")}>
          <Row label={t("settings.data.folder")} desc={<span className="font-mono break-all">{state.dataDir}</span>}>
            <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("data"))}>
              {t("common.action.open")}
            </Button>
          </Row>
          <Row
            label={t("settings.data.library")}
            desc={
              <span className="font-mono break-all">
                {state.libraryDir}
                {!customLibrary && <span className="text-dim"> · {t("common.label.default")}</span>}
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
          <p className="text-xs leading-relaxed text-dim">{t("settings.data.libraryHint")}</p>
          <p className="text-xs leading-relaxed text-dim">
            {t("settings.data.portableBefore")} <code className="font-mono">portable.txt</code> {t("settings.data.portableAfter")}
          </p>
        </Section>

        <Section title={t("common.action.reset")}>
          <Row label={t("setup.vanilla.restore")} desc={tp("settings.reset.vanillaHint", state.deployedFiles)}>
            <Button variant="danger" icon={<ShieldAlert size={15} />} onClick={() => setVanilla(true)}>
              {t("setup.vanilla.title")}
            </Button>
          </Row>
          {vanilla && <VanillaDialog onClose={() => setVanilla(false)} />}
        </Section>

        <Section title={t("settings.section.about")}>
          <AboutSection />
        </Section>
      </div>
    </div>
  );
}
