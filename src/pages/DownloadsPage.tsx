import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Download as DownloadIcon, ExternalLink, FolderOpen, Link2, Trash2, XCircle } from "lucide-react";
import { api, NEXUS_GAME_URL } from "../api";
import { useStore } from "../store";
import { Badge, Button, Empty, IconButton, Input, Progress, formatBytes } from "../components/ui";
import type { Download } from "../types";
import { t } from "../i18n";

type SpeedSample = { received: number; time: number; speed: number };

/** Smooth download speed from the progress deltas that already arrive via events. */
function useDownloadSpeeds(downloads: Download[]) {
  const samples = useRef(new Map<string, SpeedSample>());
  const [, rerender] = useState(0);

  useEffect(() => {
    const now = performance.now();
    for (const d of downloads) {
      if (d.state !== "running") {
        samples.current.delete(d.id);
        continue;
      }
      const prev = samples.current.get(d.id);
      if (!prev) {
        samples.current.set(d.id, { received: d.received, time: now, speed: 0 });
        continue;
      }
      if (d.received < prev.received) {
        samples.current.set(d.id, { received: d.received, time: now, speed: 0 });
        continue;
      }
      const elapsed = (now - prev.time) / 1000;
      if (elapsed < 0.5) {
        // Keep the window start but remember the latest byte count.
        samples.current.set(d.id, { ...prev, received: d.received });
        continue;
      }
      const instant = Math.max(0, d.received - prev.received) / elapsed;
      const speed = prev.speed > 0 ? prev.speed * 0.6 + instant * 0.4 : instant;
      samples.current.set(d.id, { received: d.received, time: now, speed });
    }
    rerender((n) => n + 1);
  }, [downloads]);

  useEffect(() => {
    const timer = setInterval(() => {
      const now = performance.now();
      let changed = false;
      for (const sample of samples.current.values()) {
        if (sample.speed !== 0 && now - sample.time > 2500) {
          sample.speed = 0;
          changed = true;
        }
      }
      if (changed) rerender((n) => n + 1);
    }, 1000);
    return () => clearInterval(timer);
  }, []);

  return samples.current;
}

export function DownloadsPage() {
  const { state, downloads, run, setPage } = useStore();
  const [link, setLink] = useState("");
  const speeds = useDownloadSpeeds(downloads);
  if (!state) return null;
  const connected = !!state.settings.nexusApiKey;
  const nxmActive = state.nexusEnabled && state.settings.nxmHandler;

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <div className="flex items-start gap-4">
          <div className="flex-1">
            <h1 className="font-display text-3xl font-semibold tracking-wide">{t("shell.nav.downloads")}</h1>
            <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">
              {t("downloads.intro.before")} <strong className="text-text">{t("downloads.intro.strong")}</strong>{" "}
              {t("downloads.intro.after")}
            </p>
          </div>
          <Button icon={<ExternalLink size={15} />} onClick={() => run(() => api.openUrl(`${NEXUS_GAME_URL}/mods/`))}>
            {t("downloads.openNexus")}
          </Button>
        </div>

        <div className="mt-5 grid grid-cols-2 gap-3">
          <Status
            ok={connected}
            label={t("downloads.status.account")}
            detail={
              state.nexusUser
                ? `${state.nexusUser.name}${state.nexusUser.isPremium ? " · Premium" : ""}`
                : connected
                  ? t("downloads.status.keySaved")
                  : t("downloads.status.notConnected")
            }
          />
          <Status
            ok={nxmActive}
            label={t("settings.nexus.nxmToggle")}
            detail={
              nxmActive
                ? t("downloads.status.nxmActive")
                : state.nexusEnabled
                  ? t("downloads.status.nxmInactive")
                  : t("downloads.status.nxmDisabled")
            }
          />
        </div>
        {state.nexusEnabled && (!connected || !state.settings.nxmHandler) && (
          <Button className="mt-3" size="sm" onClick={() => setPage("settings")}>
            {t("downloads.setup")}
          </Button>
        )}

        <div className="mt-6 flex gap-2">
          <div className="relative flex-1">
            <Link2 size={15} className="pointer-events-none absolute left-3 top-2.5 text-dim" />
            <Input
              value={link}
              onChange={(e) => setLink(e.target.value)}
              placeholder={t("downloads.linkPlaceholder")}
              className="pl-9 font-mono text-xs"
            />
          </div>
          <Button
            disabled={!link.trim().startsWith("nxm://")}
            onClick={async () => {
              await run(() => api.handleNxm(link.trim()));
              setLink("");
            }}
          >
            {t("downloads.download")}
          </Button>
        </div>

        <div className="mt-6">
          {downloads.length === 0 ? (
            <Empty icon={<DownloadIcon size={40} />} title={t("downloads.empty.title")}>
              {t("downloads.empty.body")}
            </Empty>
          ) : (
            <ul className="space-y-2">
              {downloads.map((d) => (
                <li key={d.id} className="rounded-lg border border-line bg-panel px-4 py-3">
                  <div className="flex items-center gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-medium">{d.modName ?? d.fileName}</div>
                      <div className="truncate font-mono text-[11px] text-dim">
                        {d.fileName}
                        {d.version && ` · v${d.version}`}
                      </div>
                    </div>
                    {d.state === "running" && (
                      <span className="font-mono text-xs text-muted">
                        {formatBytes(d.received)}
                        {d.total ? ` / ${formatBytes(d.total)}` : ""}
                        <span className="text-dim"> · {formatBytes(speeds.get(d.id)?.speed ?? 0)}/s</span>
                      </span>
                    )}
                    {d.state === "done" && <Badge tone="accent">{t("downloads.state.downloaded")}</Badge>}
                    {d.state === "installed" && (
                      <Badge tone="ok">
                        <CheckCircle2 size={11} /> {t("downloads.state.installed")}
                      </Badge>
                    )}
                    {d.state === "failed" && (
                      <Badge tone="danger">
                        <XCircle size={11} /> {t("common.state.error")}
                      </Badge>
                    )}
                    {(d.state === "done" || d.state === "failed") && d.received > 0 && (
                      <Button
                        size="sm"
                        variant={d.state === "done" ? "primary" : "secondary"}
                        onClick={() => run(() => api.installDownload(d.id), { busy: t("downloads.busy.installing") })}
                      >
                        {t("downloads.install")}
                      </Button>
                    )}
                    {d.state !== "running" && (
                      <>
                        <IconButton label={t("downloads.openFolder")} onClick={() => run(() => api.openLocation("downloads"))}>
                          <FolderOpen size={15} />
                        </IconButton>
                        <IconButton label={t("downloads.remove")} onClick={() => run(() => api.removeDownload(d.id, true))}>
                          <Trash2 size={15} />
                        </IconButton>
                      </>
                    )}
                  </div>
                  {d.state === "running" && (
                    <div className="mt-2.5">
                      <Progress value={d.total ? d.received / d.total : null} />
                    </div>
                  )}
                  {d.error && <p className="mt-2 whitespace-pre-line text-xs text-danger">{d.error}</p>}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

function Status({ ok, label, detail }: { ok: boolean; label: string; detail: string }) {
  return (
    <div className="flex items-center gap-3 rounded-lg border border-line bg-panel px-4 py-3">
      <span className={`h-2.5 w-2.5 rounded-full ${ok ? "bg-ok" : "bg-dim"}`} />
      <div className="min-w-0">
        <div className="text-sm font-medium">{label}</div>
        <div className="truncate text-xs text-muted">{detail}</div>
      </div>
    </div>
  );
}
