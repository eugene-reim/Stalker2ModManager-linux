import { open } from "@tauri-apps/plugin-dialog";
import { AlertTriangle, Download, FileArchive, PowerOff } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { t } from "../i18n";
import { Button } from "./ui";
import type { AppState } from "../types";

/** Lets the user pick their own UE4SS package (e.g. a Stalker 2 build from Nexus Mods). */
export async function installCustomUe4ss(
  run: <T>(fn: () => Promise<T>, opts?: { busy?: string; success?: string }) => Promise<T | undefined>,
): Promise<AppState | undefined> {
  const file = await open({
    multiple: false,
    title: t("errors.ue4ss.choosePackage"),
    filters: [{ name: "UE4SS", extensions: ["zip", "7z", "rar"] }],
  });
  if (!file || Array.isArray(file)) return undefined;
  return run(() => api.ue4ssInstallFile(file), {
    busy: t("common.state.installingUe4ss"),
    success: t("errors.ue4ss.installed"),
  });
}

/** Warns when UE4SS's game signatures no longer match the installed Stalker 2 exe – the
 *  usual cause of the game hanging or crashing on start after a game update. */
export function Ue4ssSignatureWarning({ className = "" }: { className?: string }) {
  const { state, run, setState, toast } = useStore();
  const sig = state?.tools.ue4ssSignatures;
  if (!state || !sig || sig.missing.length === 0) return null;
  const managed = !!state.tools.ue4ss.modId;
  // A library copy that is switched off cannot crash the game.
  if (sig.source === "library" && !state.tools.ue4ss.enabled) return null;

  const disable = async () => {
    const s = await run(() => api.setToolEnabled("ue4ss", false));
    if (!s) return;
    setState(s);
    const r = await run(() => api.apply(), { busy: t("common.state.applying") });
    if (r) {
      setState(r.state);
      toast("success", t("errors.ue4ss.removed"));
    }
  };

  const update = async () => {
    const s = await run(() => api.ue4ssInstall(), { busy: t("common.state.downloadingUe4ss") });
    if (!s) return;
    setState(s);
    const still = s.tools.ue4ssSignatures?.missing.length ?? 0;
    toast(still ? "info" : "success", still ? t("errors.ue4ss.noUpdate") : t("errors.ue4ss.updated"));
  };

  return (
    <div className={`flex items-start gap-3 rounded-md border border-danger/40 bg-danger-soft px-3.5 py-3 text-[13px] leading-snug ${className}`}>
      <AlertTriangle size={17} className="mt-0.5 shrink-0 text-danger" />
      <div className="min-w-0 flex-1">
        <p className="font-medium text-text">{t("errors.ue4ss.title")}</p>
        <p className="mt-1 text-muted">
          {t("errors.ue4ss.body", {
            names: sig.missing.join(", "),
          })}
        </p>
        <div className="mt-2.5 flex flex-wrap gap-2">
          {managed && state.tools.ue4ss.enabled && (
            <Button size="sm" variant="danger" icon={<PowerOff size={14} />} onClick={disable}>
              {t("errors.ue4ss.disable")}
            </Button>
          )}
          {managed && (
            <Button size="sm" icon={<Download size={14} />} onClick={update}>
              {t("errors.ue4ss.checkUpdate")}
            </Button>
          )}
          <Button
            size="sm"
            icon={<FileArchive size={14} />}
            onClick={async () => {
              const s = await installCustomUe4ss(run);
              if (s) setState(s);
            }}
          >
            {t("errors.ue4ss.installCustom")}
          </Button>
          {!managed && (
            <span className="self-center text-xs text-dim">{t("errors.ue4ss.manualNote")}</span>
          )}
        </div>
      </div>
    </div>
  );
}
