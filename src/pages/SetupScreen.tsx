import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderSearch, HardDrive } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Logo } from "../components/Shell";
import { Button, platformLabel } from "../components/ui";
import { LANGUAGES, t, type Lang } from "../i18n";
import type { DetectedInstall, Platform } from "../types";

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
  if (!state) return null;

  const chooseLanguage = async (language: Lang) => {
    setError(null);
    const s = await run(async () => {
      try {
        return await api.saveSettings({ ...state.settings, language });
      } catch {
        setError(t("common.state.error"));
        return undefined;
      }
    });
    if (s) setState(s);
  };

  const selectedPlatform: Platform | undefined = selected
    ? selected.platform ?? (looksLikeSteam(selected.path) ? "steam" : undefined)
    : undefined;

  const confirm = async () => {
    if (!selected) return;
    setError(null);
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
            <h1 className="font-display text-4xl font-semibold tracking-wide">{t("setup.found.title")}</h1>
            {state.game && !state.game.valid && (
              <p className="mt-4 rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-sm text-danger">
                {t("setup.pathInvalid")}
              </p>
            )}
            {errorAlert}
            <div className="mt-8 space-y-2">
              {state.detected.map((d) => {
                const active = selected?.path === d.path;
                return (
                  <button
                    key={d.path}
                    type="button"
                    aria-pressed={active}
                    onClick={() => select(d)}
                    className={`flex w-full items-center gap-4 rounded-lg border px-4 py-3.5 text-left transition-colors ${
                      active ? "border-accent bg-raised" : "border-line-strong bg-panel hover:border-accent/60 hover:bg-raised"
                    }`}
                  >
                    <HardDrive size={20} className="text-accent" />
                    <div className="min-w-0 flex-1">
                      <div className="font-medium">{t("setup.gameName")}</div>
                      <div className="mt-0.5 text-sm text-muted">{t(platformLabel[d.platform])}</div>
                    </div>
                  </button>
                );
              })}
              {state.detected.length === 0 && (
                <p className="rounded-lg border border-line bg-panel px-4 py-3.5 text-sm text-muted">
                  {t("setup.noneFound")}
                </p>
              )}
              {selectedManual && selected && (
                <div
                  aria-current="true"
                  className="flex w-full items-center gap-4 rounded-lg border border-accent bg-raised px-4 py-3.5 text-left"
                >
                  <HardDrive size={20} className="text-accent" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium">{folderName(selected.path)}</div>
                    <div className="mt-0.5 text-sm text-muted">{t("setup.manualFolder")}</div>
                  </div>
                </div>
              )}
            </div>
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
