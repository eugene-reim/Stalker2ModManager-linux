import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderSearch, HardDrive } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Logo } from "../components/Shell";
import { SteamPanel, type SteamSettingField } from "../components/SteamPanel";
import { Button, CardButton, PageHeader, Panel, platformLabel } from "../components/ui";
import { LANGUAGES, t, type Lang } from "../i18n";
import type { AppState, DetectedInstall, Platform, Settings } from "../types";
import { createSettingsSaveQueue } from "./settings-save-queue.mjs";

/** Mirrors the backend guess for a manually chosen Steam library folder. */
function looksLikeSteam(path: string) {
  return path.toLowerCase().includes("steamapps");
}

function folderName(path: string) {
  const trimmed = path.replace(/[\\/]+$/, "");
  const parts = trimmed.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

interface Selection {
  path: string;
  platform?: Platform;
}

export function SetupScreen() {
  const { state, run, setState } = useStore();
  const [selected, setSelected] = useState<Selection | null>(null);
  const [error, setError] = useState<string | null>(null);
  const saveQueue = useRef<ReturnType<typeof createSettingsSaveQueue<Settings, AppState>> | null>(null);
  if (!saveQueue.current) {
    saveQueue.current = createSettingsSaveQueue<Settings, AppState>({
      initialSettings: state?.settings ?? null,
      save: (nextSettings) => api.saveSettings(nextSettings),
      onSaved: (next) => setState(next),
    });
  }
  const queue = saveQueue.current;
  const pendingSettings = useRef<Promise<boolean>>(Promise.resolve(true));
  useEffect(() => {
    if (state) queue.setLatest(state.settings);
  }, [state, queue]);
  if (!state) return null;

  const saveSettings = (patch: Partial<Settings> | ((base: Settings) => Settings)) => {
    const task = queue.save(patch, state.settings);
    pendingSettings.current = task;
    return task;
  };

  const chooseLanguage = async (language: Lang) => {
    setError(null);
    const saved = await saveSettings({ language });
    if (!saved) setError(t("common.state.error"));
  };

  const updateSteamSetting = async (field: SteamSettingField, value: boolean) => {
    setError(null);
    const patch: Partial<Settings> =
      field === "steamAutoStartOffline" ? { steamAutoStartOffline: value } : { steamStartMinimized: value };
    const saved = await saveSettings(patch);
    if (!saved) setError(t("common.state.error"));
  };

  const selectedPlatform: Platform | undefined = selected
    ? selected.platform ?? (looksLikeSteam(selected.path) ? "steam" : undefined)
    : undefined;

  const confirm = async () => {
    if (!selected) return;
    setError(null);
    const saved = await pendingSettings.current;
    if (!saved) {
      setError(t("common.state.error"));
      return;
    }
    if (selectedPlatform === "steam") {
      const s = await run(async () => {
        try {
          return await api.setupSteamProfile(selected.path);
        } catch {
          setError(t("setup.steam.error"));
          return undefined;
        }
      });
      if (s) setState(s);
      return;
    }
    const s = await run(async () => {
      try {
        return await api.setGamePath(selected.path, selectedPlatform);
      } catch {
        setError(t("setup.selectError"));
        return undefined;
      }
    });
    if (s) setState(s);
  };

  const select = (d: DetectedInstall) => {
    setError(null);
    setSelected({ path: d.path, platform: d.platform });
  };

  const browse = async () => {
    const dir = await open({ directory: true, title: t("setup.choose.folderTitle") });
    if (typeof dir === "string") {
      setError(null);
      setSelected({ path: dir });
    }
  };

  const needsLanguage = state.settings.language === "auto";
  const selectedManual = selected !== null && !state.detected.some((d) => d.path === selected.path);
  const errorAlert = error && (
    <p role="alert" className="mt-4 rounded-md border border-danger/40 bg-danger-soft px-3 py-2 type-ui-body text-danger">
      {error}
    </p>
  );

  return (
    <div className="pda-texture flex h-full items-start justify-center overflow-y-auto bg-canvas p-8 text-text-primary">
      <div className="my-auto w-full max-w-xl">
        <div className="mb-8 flex items-center gap-3 text-accent">
          <Logo />
          <span className="type-ui-page-title text-text-primary">S2MM</span>
        </div>
        {needsLanguage ? (
          <>
            <PageHeader title={t("setup.language.title")} description={t("setup.language.hint")} />
            {errorAlert}
            <div className="mt-8 grid gap-2">
              {LANGUAGES.map((l) => (
                <CardButton
                  key={l.id}
                  onClick={() => chooseLanguage(l.id)}
                  className="flex w-full items-center hover:border-border-control"
                >
                  <span className="type-ui-label-strong">{l.label}</span>
                </CardButton>
              ))}
            </div>
          </>
        ) : (
          <>
            <PageHeader title={t("setup.found.title")} />
            {state.game && !state.game.valid && (
              <p className="mt-4 rounded-md border border-danger/40 bg-danger-soft px-3 py-2 type-ui-body text-danger">
                {t("setup.pathInvalid")}
              </p>
            )}
            {errorAlert}
            <div className="mt-8 space-y-2">
              {state.detected.map((d) => {
                const active = selected?.path === d.path;
                return (
                  <CardButton
                    key={d.path}
                    aria-pressed={active}
                    onClick={() => select(d)}
                    surface={active ? "raised" : "panel"}
                    selected={active}
                    className={`flex w-full items-center gap-4 ${active ? "" : "hover:border-border-control"}`}
                  >
                    <HardDrive size={20} className="text-accent" />
                    <div className="min-w-0 flex-1">
                      <div className="type-ui-label-strong">{t("setup.gameName")}</div>
                      <div className="mt-0.5 type-ui-body text-text-secondary">{t(platformLabel[d.platform])}</div>
                    </div>
                  </CardButton>
                );
              })}
              {state.detected.length === 0 && (
                <Panel className="px-4! py-3.5!">
                  <p className="type-ui-body text-text-secondary">{t("setup.noneFound")}</p>
                </Panel>
              )}
              {selectedManual && selected && (
                <Panel
                  surface="raised"
                  selected
                  aria-current="true"
                  className="flex w-full items-center gap-4 px-4! py-3.5! text-left"
                >
                  <HardDrive size={20} className="text-accent" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate type-ui-label-strong">{folderName(selected.path)}</div>
                    <div className="mt-0.5 type-ui-body text-text-secondary">{t("setup.manualFolder")}</div>
                  </div>
                </Panel>
              )}
            </div>
            {selectedPlatform === "steam" && (
              <Panel className="mt-5 space-y-5 px-5! py-5!">
                <SteamPanel
                  variant="setup"
                  client={state.steamClient}
                  settings={state.settings}
                  onToggle={updateSteamSetting}
                />
              </Panel>
            )}
            <div className="mt-5 flex flex-wrap gap-2">
              <Button variant="primary" disabled={!selected} onClick={confirm}>
                {t("setup.continue")}
              </Button>
              <Button icon={<FolderSearch size={16} />} onClick={browse}>
                {t("setup.browse")}
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
