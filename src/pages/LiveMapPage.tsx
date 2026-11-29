import { useEffect, useState, type ReactNode } from "react";
import { AlertTriangle, CheckCircle2, Circle, Download, ExternalLink, Map as MapIcon, Play, Square, Upload } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Toggle } from "../components/ui";
import type { LiveStatus } from "../types";
import { t } from "../i18n";
import { Ue4ssSignatureWarning } from "../components/Ue4ssSignatureWarning";

function Step({ done, title, children, action }: { done: boolean; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <li className="flex items-start gap-3 px-4 py-3.5">
      {done ? <CheckCircle2 size={18} className="mt-0.5 shrink-0 text-ok" /> : <Circle size={18} className="mt-0.5 shrink-0 text-dim" />}
      <div className="min-w-0 flex-1">
        <div className="text-sm font-medium">{title}</div>
        {children && <div className="mt-0.5 text-xs leading-relaxed text-muted">{children}</div>}
      </div>
      {action}
    </li>
  );
}

export function LiveMapPage() {
  const { state, run, setState, toast } = useStore();
  const [status, setStatus] = useState<LiveStatus | null>(null);

  useEffect(() => {
    let alive = true;
    const poll = () =>
      api
        .livemapStatus()
        .then((s) => alive && setStatus(s))
        .catch(() => {});
    poll();
    const timer = setInterval(poll, 1500);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);

  if (!state) return null;
  const { ue4ss, ue4ssInGame, liveMapMod } = state.tools;
  const ue4ssReady = (!!ue4ss.modId && ue4ss.enabled) || (!ue4ss.modId && ue4ssInGame);
  const modReady = !!liveMapMod.modId && liveMapMod.enabled;
  const applied = ue4ssReady && modReady && !state.pending;
  const pos = status?.position;
  const live = !!pos?.ok && pos.age < 6;
  const ue4ssLog = status?.ue4ssLog ?? state.tools.ue4ssLog;
  const ue4ssFailed = ue4ssLog?.state === "failed" && !live;

  const apply = async () => {
    const r = await run(() => api.apply(), { busy: t("common.state.applying") });
    if (r) setState(r.state);
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-7">
        <h1 className="font-display text-3xl font-semibold tracking-wide">{t("shell.nav.liveMap")}</h1>
        <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">
          {t("livemap.intro.before")}{" "}
          <button className="text-accent hover:underline" onClick={() => run(() => api.openUrl("https://github.com/joric/stalker"))}>
            {t("livemap.intro.link")}
          </button>
          {t("livemap.intro.after")}
        </p>

        <Ue4ssSignatureWarning className="mt-6" />
        {ue4ssFailed && (
          <div role="alert" className="mt-5 rounded-lg border border-danger/40 bg-danger-soft px-4 py-3">
            <div className="flex items-center gap-2 text-sm font-medium text-danger">
              <AlertTriangle size={17} className="shrink-0" />
              {t("livemap.ue4ss.failed.title")}
            </div>
            <p className="mt-2 text-xs leading-relaxed text-text">{t("livemap.ue4ss.failed.body")}</p>
            {ue4ssLog.detail && (
              <pre className="mt-3 whitespace-pre-wrap break-words font-mono text-[11px] leading-relaxed text-muted">{ue4ssLog.detail}</pre>
            )}
            {ue4ssLog.logPath && <p className="mt-2 break-all font-mono text-[10px] text-dim">{ue4ssLog.logPath}</p>}
          </div>
        )}
        <ol className="mt-6 divide-y divide-line rounded-lg border border-line bg-panel">
          <Step
            done={ue4ssReady && !ue4ssFailed}
            title="UE4SS"
            action={
              ue4ss.modId ? (
                <Toggle
                  label={t("settings.ue4ss.enabled")}
                  checked={ue4ss.enabled}
                  onChange={async (v) => {
                    const s = await run(() => api.setToolEnabled("ue4ss", v));
                    if (s) setState(s);
                  }}
                />
              ) : (
                !ue4ssInGame && (
                  <Button
                    size="sm"
                    icon={<Download size={14} />}
                    onClick={async () => {
                      const s = await run(() => api.ue4ssInstall(), {
                        busy: t("common.state.downloadingUe4ss"),
                        success: t("settings.ue4ss.installedToast"),
                      });
                      if (s) setState(s);
                    }}
                  >
                    {t("common.action.install")}
                  </Button>
                )
              )
            }
          >
            {ue4ss.modId
              ? t("livemap.ue4ss.managed", { v: ue4ss.version ? ` (${ue4ss.version})` : "" })
              : ue4ssInGame
                ? t("livemap.ue4ss.manual")
                : t("livemap.ue4ss.description")}
          </Step>
          <Step
            done={modReady}
            title={t("livemap.mod.title")}
            action={
              liveMapMod.modId ? (
                <Toggle
                  label={t("livemap.mod.toggle")}
                  checked={liveMapMod.enabled}
                  onChange={async (v) => {
                    const s = await run(() => api.setToolEnabled("livemap", v));
                    if (s) setState(s);
                  }}
                />
              ) : (
                <Button
                  size="sm"
                  icon={<Download size={14} />}
                  onClick={async () => {
                    const s = await run(() => api.livemapInstallMod(), { success: t("livemap.mod.added") });
                    if (s) setState(s);
                  }}
                >
                  {t("common.action.add")}
                </Button>
              )
            }
          >
            {t("livemap.mod.body.before")} <code className="font-mono">{"%LOCALAPPDATA%\\S2MM-Live\\live.json"}</code>{" "}
            {t("livemap.mod.body.after")}
          </Step>
          <Step
            done={applied}
            title={t("livemap.apply.title")}
            action={
              state.pending && (
                <Button size="sm" variant="primary" icon={<Upload size={14} />} onClick={apply}>
                  {t("common.action.apply")}
                </Button>
              )
            }
          >
            {t("livemap.apply.hint")}
          </Step>
          <Step
            done={!!status?.running}
            title={t("livemap.server.title")}
            action={
              status?.running ? (
                <div className="flex gap-2">
                  <Button size="sm" variant="primary" icon={<ExternalLink size={14} />} onClick={() => run(() => api.livemapStart(true))}>
                    {t("livemap.server.open")}
                  </Button>
                  <Button size="sm" icon={<Square size={13} />} onClick={() => run(() => api.livemapStop()).then((s) => s && setStatus(s))}>
                    {t("livemap.server.stop")}
                  </Button>
                </div>
              ) : (
                <Button
                  size="sm"
                  variant="primary"
                  icon={<Play size={14} />}
                  onClick={async () => {
                    const s = await run(() => api.livemapStart(true));
                    if (s) {
                      setStatus(s);
                      toast("info", t("livemap.server.opening"));
                    }
                  }}
                >
                  {t("livemap.server.start")}
                </Button>
              )
            }
          >
            {status?.url ? <span className="font-mono">{status.url}</span> : t("livemap.server.port", { port: state.settings.mapPort })}
          </Step>
        </ol>

        <div className="mt-6 flex items-center gap-4 rounded-lg border border-line bg-panel px-5 py-4">
          <MapIcon size={28} className={live ? "text-accent" : "text-dim"} />
          <div className="flex-1">
            <div className="flex items-center gap-2 text-sm font-medium">
              <span className={`h-2 w-2 rounded-full ${live ? "pulse-dot bg-ok" : "bg-dim"}`} />
              {live ? t("livemap.status.connected") : pos?.ok ? t("livemap.status.last", { n: pos.age }) : t("livemap.status.none")}
            </div>
            {pos?.ok && (
              <div className="mt-1 font-mono text-xs text-muted">
                X {Math.round(pos.x)} · Y {Math.round(pos.y)} · Z {Math.round(pos.z)} · {t("livemap.facing")} {Math.round(pos.yaw)}°
              </div>
            )}
          </div>
        </div>
        <p className="mt-3 text-xs leading-relaxed text-dim">{t("livemap.footer")}</p>
      </div>
    </div>
  );
}
