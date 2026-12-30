import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Loader2 } from "lucide-react";
import { api } from "./api";
import { useStore } from "./store";
import { BusyOverlay, DropOverlay, Sidebar, Toasts, TopBar } from "./components/Shell";
import { ModsPage } from "./pages/ModsPage";
import { ConflictsPage } from "./pages/ConflictsPage";
import { OverwritePage } from "./pages/OverwritePage";
import { TweaksPage } from "./pages/TweaksPage";
import { DownloadsPage } from "./pages/DownloadsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupScreen } from "./pages/SetupScreen";
import { OptionsDialog } from "./pages/OptionsDialog";
import { KeybindsPage } from "./pages/KeybindsPage";
import { McmPage } from "./pages/McmPage";
import { ToolsPage } from "./pages/ToolsPage";
import { t, tp } from "./i18n";

export function useInstall() {
  const { run, setState, toast, setOptionsFor, setSelectedMod } = useStore();
  return async (paths: string[]) => {
    if (paths.length === 0) return;
    const r = await run(() => api.addMods(paths), {
      busy: paths.length === 1 ? t("common.state.installing") : tp("common.state.installingCount", paths.length),
    });
    if (!r) return;
    setState(r.state);
    r.errors.forEach((e) => toast("error", e));
    if (r.added.length) {
      toast("success", r.added.length === 1 ? t("common.toast.modInstalled") : tp("common.toast.modsInstalled", r.added.length));
      setSelectedMod(r.added[r.added.length - 1]);
      const setup = r.state.mods.find((m) => r.added.includes(m.id) && m.needsSetup);
      if (setup) setOptionsFor(setup.id);
    }
  };
}

export default function App() {
  const { state, page, optionsFor, setOptionsFor } = useStore();
  const [dragging, setDragging] = useState(false);
  const install = useInstall();

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        install(p.paths);
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!state) {
    return (
      <div className="flex h-full items-center justify-center bg-canvas type-ui-body text-text-secondary">
        <Loader2 className="mr-3 animate-spin text-accent" /> {t("common.state.loading")}
      </div>
    );
  }

  if (!state.game || !state.game.valid) {
    return (
      <>
        <SetupScreen />
        <Toasts />
        <BusyOverlay />
      </>
    );
  }

  const conflictCount = state.mods.filter((m) => m.enabled && m.conflicts.loses > 0).length;

  return (
    <div className="flex h-full bg-canvas">
      <Sidebar conflictCount={conflictCount} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        {!!state.recoveryWarnings.length && (
          <div
            role="alert"
            className="max-h-32 shrink-0 overflow-y-auto border-b border-accent/30 bg-accent-soft px-5 py-3 type-ui-caption text-text-primary"
          >
            <div className="mb-1 type-ui-label-strong text-accent">{t("shell.recovery.title")}</div>
            {state.recoveryWarnings.map((warning, index) => (
              <p key={index}>{warning}</p>
            ))}
          </div>
        )}
        <main className="min-h-0 flex-1 bg-canvas">
          {page === "mods" && <ModsPage />}
          {page === "conflicts" && <ConflictsPage />}
          {page === "overwrite" && <OverwritePage />}
          {page === "tweaks" && <TweaksPage />}
          {page === "keybinds" && <KeybindsPage />}
          {page === "mcm" && <McmPage />}
          {page === "tools" && <ToolsPage />}
          {page === "downloads" && <DownloadsPage />}
          {page === "settings" && <SettingsPage />}
        </main>
      </div>
      {optionsFor && <OptionsDialog key={optionsFor} modId={optionsFor} onClose={() => setOptionsFor(null)} />}
      <DropOverlay active={dragging} />
      <Toasts />
      <BusyOverlay />
    </div>
  );
}
