import { useEffect, useId, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Loader2 } from "lucide-react";
import { api, type AddRejection } from "./api";
import { useStore } from "./store";
import { Button, Modal, Panel } from "./components/ui";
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
import { t, tp } from "./i18n";

export function useInstall() {
  const { run, setState, toast, setOptionsFor, setSelectedMod, setRejectedInstall } = useStore();
  return async (paths: string[]) => {
    if (paths.length === 0) return;
    const r = await run(() => api.addMods(paths), {
      busy: paths.length === 1 ? t("common.state.installing") : tp("common.state.installingCount", paths.length),
    });
    if (!r) return;
    setState(r.state);
    r.errors.forEach((e) => toast("error", e));
    setRejectedInstall(r.rejected);
    if (r.added.length) {
      toast("success", r.added.length === 1 ? t("common.toast.modInstalled") : tp("common.toast.modsInstalled", r.added.length));
      setSelectedMod(r.added[r.added.length - 1]);
      const setup = r.state.mods.find((m) => r.added.includes(m.id) && m.needsSetup);
      if (setup) setOptionsFor(setup.id);
    }
  };
}

function RejectedInstallDialog({ rejected, onClose }: { rejected: AddRejection[]; onClose: () => void }) {
  const descriptionId = useId();
  return (
    <Modal
      title={t("mods.install.rejectedTitle")}
      onClose={onClose}
      width="max-w-md"
      role="alertdialog"
      hideClose
      dismissible={false}
      describedBy={descriptionId}
      footer={
        <Button variant="primary" onClick={onClose} autoFocus>
          {t("mods.install.rejectedClose")}
        </Button>
      }
    >
      <p id={descriptionId} className="type-ui-body text-text-secondary">
        {t("mods.install.rejectedDescription")}
      </p>
      <div className="mt-4 flex flex-col gap-3">
        {rejected.map((item, index) => (
          <Panel key={`${index}-${item.file}`} surface="raised">
            <div className="break-all type-mono-code-path text-text-primary">{item.file}</div>
            <div className="mt-1.5 type-ui-caption text-text-secondary">{item.reason}</div>
          </Panel>
        ))}
      </div>
      <div className="mt-3 rounded-lg bg-control [background-image:linear-gradient(var(--color-info-soft),var(--color-info-soft))] px-4 py-3 type-ui-caption text-info">
        {t("mods.install.rejectedNote")}
      </div>
    </Modal>
  );
}

export default function App() {
  const { state, page, optionsFor, setOptionsFor, rejectedInstall, setRejectedInstall } = useStore();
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
          {page === "downloads" && <DownloadsPage />}
          {page === "settings" && <SettingsPage />}
        </main>
      </div>
      {optionsFor && <OptionsDialog key={optionsFor} modId={optionsFor} onClose={() => setOptionsFor(null)} />}
      {rejectedInstall.length > 0 && (
        <RejectedInstallDialog rejected={rejectedInstall} onClose={() => setRejectedInstall([])} />
      )}
      <DropOverlay active={dragging} />
      <Toasts />
      <BusyOverlay />
    </div>
  );
}
