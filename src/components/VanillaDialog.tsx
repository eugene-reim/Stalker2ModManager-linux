import { useState } from "react";
import { FolderOpen, ShieldCheck } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Modal } from "./ui";
import type { VanillaReport } from "../types";
import { t, tp } from "../i18n";

const optionList = [
  {
    key: "ue4ss",
    title: "setup.vanilla.option.ue4ss.title",
    desc: "setup.vanilla.option.ue4ss.desc",
  },
  {
    key: "engineIni",
    title: "setup.vanilla.option.engineIni.title",
    desc: "setup.vanilla.option.engineIni.desc",
  },
  {
    key: "foreignMods",
    title: "setup.vanilla.option.foreignMods.title",
    desc: "setup.vanilla.option.foreignMods.desc",
  },
] as const;

type Options = { ue4ss: boolean; engineIni: boolean; foreignMods: boolean };

/** Restores an unmodded game; `welcome` turns it into the first-start dialog. */
export function VanillaDialog({ welcome = false, onClose }: { welcome?: boolean; onClose: () => void }) {
  const { run, setState } = useStore();
  const [opts, setOpts] = useState<Options>({ ue4ss: true, engineIni: true, foreignMods: true });
  const [report, setReport] = useState<VanillaReport | null>(null);

  const skip = async () => {
    if (welcome) {
      const s = await run(() => api.finishFirstRun());
      if (s) setState(s);
    }
    onClose();
  };

  const restore = async () => {
    const r = await run(() => api.restoreVanilla(opts), { busy: t("common.state.restoringVanilla") });
    if (r) {
      setState(r.state);
      setReport(r.report);
    }
  };

  if (report) {
    return (
      <Modal
        title={t("setup.vanilla.restored")}
        onClose={onClose}
        width="max-w-lg"
        footer={
          <Button variant="primary" onClick={onClose}>
            {t("common.action.done")}
          </Button>
        }
      >
        <div className="flex items-start gap-3">
          <ShieldCheck size={22} className="mt-0.5 shrink-0 text-ok" />
          <div className="space-y-2 text-[13px] leading-relaxed">
            <p>{t("setup.vanilla.restoredBody")}</p>
            <ul className="list-disc space-y-0.5 pl-4 text-muted">
              <li>{tp("setup.vanilla.report.removed", report.removedDeployed)}</li>
              {report.moved.length > 0 && <li>{tp("setup.vanilla.report.moved", report.moved.length)}</li>}
              {report.engineIniReset.length > 0 && (
                <li>{t("setup.vanilla.report.engineIniReset", { n: report.engineIniReset.length })}</li>
              )}
              {report.removedDeployed === 0 && report.moved.length === 0 && report.engineIniReset.length === 0 && (
                <li>{t("setup.vanilla.report.none")}</li>
              )}
            </ul>
            {report.quarantine && (
              <p className="text-muted">
                {t("setup.vanilla.report.backupNote")}{" "}
                <button
                  className="inline-flex items-center gap-1 text-accent hover:underline"
                  onClick={() => run(() => api.openFolder(report.quarantine!))}
                >
                  <FolderOpen size={13} /> {t("common.action.open")}
                </button>
              </p>
            )}
            <p className="text-muted">{t("setup.vanilla.report.libraryNote")}</p>
          </div>
        </div>
      </Modal>
    );
  }

  return (
    <Modal
      title={welcome ? t("setup.vanilla.welcomeTitle") : t("setup.vanilla.title")}
      onClose={skip}
      width="max-w-lg"
      footer={
        <>
          <Button variant="ghost" onClick={skip}>
            {welcome ? t("common.action.skip") : t("common.action.cancel")}
          </Button>
          <Button variant="primary" icon={<ShieldCheck size={16} />} onClick={restore}>
            {t("setup.vanilla.restore")}
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-relaxed text-muted">
        {welcome ? t("setup.vanilla.welcomeBody") : t("setup.vanilla.intro")} {t("setup.vanilla.removeAll")}
      </p>
      <div className="mt-4 space-y-2">
        {optionList.map((o) => (
          <label
            key={o.key}
            className="flex cursor-pointer items-start gap-3 rounded-lg border border-line bg-bg px-3.5 py-2.5 hover:border-line-strong"
          >
            <input
              type="checkbox"
              checked={opts[o.key]}
              onChange={(e) => setOpts((x) => ({ ...x, [o.key]: e.target.checked }))}
              className="mt-0.5 accent-[var(--color-accent)]"
            />
            <span>
              <span className="block text-sm font-medium">{t(o.title)}</span>
              <span className="mt-0.5 block text-xs leading-relaxed text-muted">{t(o.desc)}</span>
            </span>
          </label>
        ))}
      </div>
      <p className="mt-3 text-xs text-dim">{t("setup.vanilla.closedGame")}</p>
    </Modal>
  );
}
