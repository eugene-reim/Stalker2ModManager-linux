import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, FolderSearch, HardDrive, Play } from "lucide-react";
import { api, errorText } from "../api";
import { useStore } from "../store";
import { Logo } from "../components/Shell";
import { Button, platformLabel } from "../components/ui";
import { LANGUAGES, t, type Lang } from "../i18n";
import type { Platform, SteamSetupSuggestion } from "../types";

/** Mirrors the backend guess for a manually chosen Steam library folder. */
function looksLikeSteam(path: string) {
  return path.toLowerCase().includes("steamapps");
}

export function SetupScreen() {
  const { state, run, setState } = useStore();
  const [steamPath, setSteamPath] = useState<string | null>(null);
  const [suggestion, setSuggestion] = useState<SteamSetupSuggestion | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (!state) return null;

  const showError = (e: unknown) => {
    const message = errorText(e).trim();
    setError(message || t("setup.steam.error"));
  };

  const chooseLanguage = async (language: Lang) => {
    setError(null);
    const s = await run(async () => {
      try {
        return await api.saveSettings({ ...state.settings, language });
      } catch (e) {
        const message = errorText(e).trim();
        setError(message || t("common.state.error"));
        return undefined;
      }
    });
    if (s) setState(s);
  };

  const previewSteam = async (path: string) => {
    setError(null);
    setSteamPath(null);
    setSuggestion(null);
    await run(async () => {
      try {
        const next = await api.suggestSteamSetup(path);
        setSteamPath(path);
        setSuggestion(next);
      } catch (e) {
        showError(e);
      }
    });
  };

  const choose = async (path: string, platform?: Platform) => {
    setError(null);
    if (platform === "steam" || (platform === undefined && looksLikeSteam(path))) {
      await previewSteam(path);
      return;
    }
    setSteamPath(null);
    setSuggestion(null);
    const s = await run(() => api.setGamePath(path, platform));
    if (s) setState(s);
  };

  const confirmSteam = async () => {
    if (!steamPath) return;
    setError(null);
    const s = await run(async () => {
      try {
        return await api.setupSteamProfile(steamPath);
      } catch (e) {
        showError(e);
        return undefined;
      }
    });
    if (s) setState(s);
  };

  const back = () => {
    setError(null);
    setSteamPath(null);
    setSuggestion(null);
  };

  const browse = async () => {
    const dir = await open({ directory: true, title: t("setup.choose.folderTitle") });
    if (typeof dir === "string") choose(dir);
  };

  const preview = steamPath !== null && suggestion !== null;
  const needsLanguage = state.settings.language === "auto";
  const errorAlert = error && (
    <p role="alert" className="mt-4 rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-sm text-danger">
      {error}
    </p>
  );

  return (
    <div className="pda-texture flex h-full items-center justify-center p-8">
      <div className="w-full max-w-xl">
        <div className="mb-8 flex items-center gap-3 text-accent">
          <Logo />
          <span className="font-display text-3xl font-bold tracking-wider text-text">S2MM</span>
        </div>
        {needsLanguage ? (
          <>
            <h1 className="font-display text-4xl font-semibold tracking-wide">{t("setup.language.title")}</h1>
            <p className="mt-3 text-[15px] leading-relaxed text-muted">{t("setup.language.hint")}</p>
            {errorAlert}
            <div className="mt-8 grid gap-2">
              {LANGUAGES.map((l) => (
                <button
                  key={l.id}
                  type="button"
                  onClick={() => chooseLanguage(l.id)}
                  className="flex w-full items-center rounded-lg border border-line-strong bg-panel px-4 py-3.5 text-left transition-colors hover:border-accent/60 hover:bg-raised"
                >
                  <span className="font-medium">{l.label}</span>
                </button>
              ))}
            </div>
          </>
        ) : (
          <>
            <h1 className="font-display text-4xl font-semibold tracking-wide">{t("setup.title")}</h1>
            <p className="mt-3 text-[15px] leading-relaxed text-muted">
              {t("setup.intro.before")}{" "}
              <code className="font-mono text-[13px] text-text">Stalker2\Content\Paks\~mods</code>. {t("setup.intro.after")}
            </p>
            {state.game && !state.game.valid && (
              <p className="mt-4 rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-sm text-danger">
                {t("setup.pathInvalid", { path: state.game.path })}
              </p>
            )}
            {errorAlert}

            {preview ? (
              <section className="mt-8 rounded-xl border border-accent/30 bg-panel p-5">
                <h2 className="font-display text-2xl font-semibold tracking-wide">{t("setup.steam.title")}</h2>
                <div className="mt-1 truncate font-mono text-xs text-muted">{steamPath}</div>
                <dl className="mt-4 space-y-3">
                  <div>
                    <dt className="text-xs text-dim">{t("setup.steam.exe")}</dt>
                    <dd className="mt-0.5 break-all font-mono text-xs text-text">{suggestion.exe}</dd>
                  </div>
                  <div>
                    <dt className="text-xs text-dim">{t("setup.steam.prefix")}</dt>
                    <dd className="mt-0.5 break-all font-mono text-xs text-text">{suggestion.prefix}</dd>
                  </div>
                  <div>
                    <dt className="text-xs text-dim">{t("setup.steam.runner")}</dt>
                    <dd className="mt-0.5 break-all font-mono text-xs text-text">{suggestion.runner}</dd>
                  </div>
                </dl>
                <div className="mt-5 flex gap-2">
                  <Button variant="primary" icon={<Play size={16} />} onClick={confirmSteam}>
                    {t("setup.steam.start")}
                  </Button>
                  <Button icon={<ArrowLeft size={16} />} onClick={back}>
                    {t("setup.steam.back")}
                  </Button>
                </div>
              </section>
            ) : (
              <>
                <div className="mt-8 space-y-2">
                  {state.detected.length > 0 && (
                    <div className="label-caps mb-2 text-xs text-dim">{t("setup.detected.title")}</div>
                  )}
                  {state.detected.map((d) => (
                    <button
                      key={d.path}
                      onClick={() => choose(d.path, d.platform)}
                      className="flex w-full items-center gap-4 rounded-lg border border-line-strong bg-panel px-4 py-3.5 text-left transition-colors hover:border-accent/60 hover:bg-raised"
                    >
                      <HardDrive size={20} className="text-accent" />
                      <div className="min-w-0 flex-1">
                        <div className="font-medium">{t(platformLabel[d.platform])}</div>
                        <div className="truncate font-mono text-xs text-muted">{d.path}</div>
                      </div>
                      <span className="text-sm text-accent">{t("common.action.use")}</span>
                    </button>
                  ))}
                  {state.detected.length === 0 && (
                    <p className="rounded-lg border border-line bg-panel px-4 py-3.5 text-sm text-muted">
                      {t("setup.noneFound")}
                    </p>
                  )}
                </div>
                <Button className="mt-5" icon={<FolderSearch size={16} />} onClick={browse}>
                  {t("setup.browse")}
                </Button>
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}
