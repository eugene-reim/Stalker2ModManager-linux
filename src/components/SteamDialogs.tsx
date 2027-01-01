import { useId } from "react";
import { AlertTriangle, Download } from "lucide-react";
import { Badge, Button, Modal, Panel, Progress, formatBytes } from "./ui";
import { steamDownloadPercent } from "./steam-flow.mjs";
import type { SteamDownload, SteamDownloadState } from "../types";
import { t, type MessageKey } from "../i18n";

const DOWNLOAD_LABELS: Record<SteamDownloadState, { stateKey: MessageKey; detailKey: MessageKey }> = {
  downloading: {
    stateKey: "steam.downloads.state.downloading",
    detailKey: "steam.downloads.row.downloading",
  },
  queued: {
    stateKey: "steam.downloads.state.queued",
    detailKey: "steam.downloads.row.queued",
  },
};

export function SteamOnlineDialog({
  onCancel,
  onContinueOnline,
  onRestartOffline,
}: {
  onCancel: () => void;
  onContinueOnline: () => void;
  onRestartOffline: () => void;
}) {
  const descriptionId = useId();
  return (
    <Modal
      title={t("steam.online.title")}
      describedBy={descriptionId}
      onClose={onCancel}
      width="max-w-xl"
      footer={
        <div className="flex min-w-0 flex-1 flex-wrap justify-end gap-2">
          <Button variant="ghost" autoFocus onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="secondary" onClick={onContinueOnline}>
            {t("steam.action.continueOnline")}
          </Button>
          <Button variant="primary" onClick={onRestartOffline}>
            {t("steam.action.restartOffline")}
          </Button>
        </div>
      }
    >
      <p id={descriptionId} className="type-ui-body text-text-secondary">
        {t("steam.online.description")}
      </p>
      <p className="mt-3 type-ui-body text-text-primary">{t("steam.online.bodyRestart")}</p>
      <p className="mt-2 type-ui-body text-text-secondary">{t("steam.online.bodyKeep")}</p>
      <p className="mt-4 rounded-md bg-control px-3 py-2 type-ui-caption text-text-secondary">
        {t("steam.online.note")}
      </p>
    </Modal>
  );
}

export function SteamDownloadsDialog({
  downloads,
  onCancel,
  onRestartOffline,
}: {
  downloads: SteamDownload[];
  onCancel: () => void;
  onRestartOffline: () => void;
}) {
  const descriptionId = useId();
  return (
    <Modal
      title={t("steam.downloads.title")}
      describedBy={descriptionId}
      onClose={onCancel}
      width="max-w-xl"
      footer={
        <>
          <Button variant="ghost" autoFocus onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="primary" onClick={onRestartOffline}>
            {t("steam.action.restartOffline")}
          </Button>
        </>
      }
    >
      <p id={descriptionId} className="type-ui-body text-text-secondary">
        {t("steam.downloads.description")}
      </p>
      <div className="mt-3 flex items-start gap-2 rounded-md border border-accent/30 bg-accent-soft px-3 py-2">
        <AlertTriangle size={16} className="mt-0.5 shrink-0 text-accent" />
        <p className="type-ui-body text-text-primary">{t("steam.downloads.warning")}</p>
      </div>
      <ul className="mt-4 space-y-2">
        {downloads.map((download) => {
          const percent = steamDownloadPercent(download);
          const labels = DOWNLOAD_LABELS[download.state];
          return (
            <li key={download.appId}>
              <Panel className="space-y-2 px-4! py-3!">
                <div className="flex items-center gap-3">
                  <Download size={16} className="shrink-0 text-text-tertiary" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate type-ui-label-strong text-text-primary">{download.name}</div>
                    <div className="mt-0.5 type-ui-caption text-text-secondary">
                      {t(labels.detailKey, {
                        percent,
                        downloaded: formatBytes(download.downloadedBytes),
                        total: formatBytes(download.totalBytes),
                      })}
                    </div>
                  </div>
                  <Badge tone={download.state === "downloading" ? "accent" : "neutral"}>
                    {t(labels.stateKey)}
                  </Badge>
                </div>
                {download.state === "downloading" && (
                  <Progress
                    value={download.totalBytes > 0 ? download.downloadedBytes / download.totalBytes : null}
                  />
                )}
              </Panel>
            </li>
          );
        })}
      </ul>
      <p className="mt-4 type-ui-caption text-text-tertiary">{t("steam.downloads.note")}</p>
    </Modal>
  );
}
