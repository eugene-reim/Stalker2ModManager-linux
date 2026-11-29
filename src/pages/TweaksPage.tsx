import { useEffect, useMemo, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { FileDown, FileUp, FolderOpen, History, Plus, RotateCcw, Save, Trash2 } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Badge, Button, IconButton, Modal, SectionTitle, Toggle, confirmDialog } from "../components/ui";
import type { TweakState } from "../types";
import { t, tp, type MessageKey } from "../i18n";

type Def =
  | { key: string; label: MessageKey; desc: MessageKey; kind: "toggle"; on: string }
  | {
      key: string;
      label: MessageKey;
      desc: MessageKey;
      kind: "number";
      min: number;
      max: number;
      step: number;
      unit?: string;
      suggest: number;
    };

const CATALOG: { title: MessageKey; items: Def[] }[] = [
  {
    title: "tweaks.catalog.quality.title",
    items: [
      {
        key: "r.SceneColorFringeQuality",
        label: "tweaks.catalog.chromatic.label",
        desc: "tweaks.catalog.chromatic.desc",
        kind: "toggle",
        on: "0",
      },
      {
        key: "r.Tonemapper.Quality",
        label: "tweaks.catalog.tonemapper.label",
        desc: "tweaks.catalog.tonemapper.desc",
        kind: "toggle",
        on: "1",
      },
      { key: "r.FilmGrain", label: "tweaks.catalog.filmGrain.label", desc: "tweaks.catalog.filmGrain.desc", kind: "toggle", on: "0" },
      {
        key: "r.DepthOfFieldQuality",
        label: "tweaks.catalog.depthOfField.label",
        desc: "tweaks.catalog.depthOfField.desc",
        kind: "toggle",
        on: "0",
      },
      {
        key: "r.MotionBlurQuality",
        label: "tweaks.catalog.motionBlur.label",
        desc: "tweaks.catalog.motionBlur.desc",
        kind: "toggle",
        on: "0",
      },
      {
        key: "r.LensFlareQuality",
        label: "tweaks.catalog.lensFlare.label",
        desc: "tweaks.catalog.lensFlare.desc",
        kind: "toggle",
        on: "0",
      },
      {
        key: "r.Tonemapper.Sharpen",
        label: "tweaks.catalog.sharpen.label",
        desc: "tweaks.catalog.sharpen.desc",
        kind: "number",
        min: 0,
        max: 2,
        step: 0.1,
        suggest: 0.6,
      },
    ],
  },
  {
    title: "tweaks.catalog.performance.title",
    items: [
      {
        key: "r.Streaming.PoolSize",
        label: "tweaks.catalog.poolSize.label",
        desc: "tweaks.catalog.poolSize.desc",
        kind: "number",
        min: 1000,
        max: 20000,
        step: 500,
        unit: "MB",
        suggest: 6000,
      },
      {
        key: "r.Streaming.LimitPoolSizeToVRAM",
        label: "tweaks.catalog.limitPool.label",
        desc: "tweaks.catalog.limitPool.desc",
        kind: "toggle",
        on: "1",
      },
      {
        key: "D3D12.PSO.DiskCache",
        label: "tweaks.catalog.psoDiskCache.label",
        desc: "tweaks.catalog.psoDiskCache.desc",
        kind: "toggle",
        on: "1",
      },
      {
        key: "D3D12.PSO.DriverOptimizedDiskCache",
        label: "tweaks.catalog.psoDriverCache.label",
        desc: "tweaks.catalog.psoDriverCache.desc",
        kind: "toggle",
        on: "1",
      },
    ],
  },
  {
    title: "tweaks.catalog.view.title",
    items: [
      {
        key: "r.ViewDistanceScale",
        label: "tweaks.catalog.viewDistance.label",
        desc: "tweaks.catalog.viewDistance.desc",
        kind: "number",
        min: 0.5,
        max: 3,
        step: 0.1,
        suggest: 1.5,
      },
      {
        key: "foliage.LODDistanceScale",
        label: "tweaks.catalog.foliageDistance.label",
        desc: "tweaks.catalog.foliageDistance.desc",
        kind: "number",
        min: 0.5,
        max: 4,
        step: 0.25,
        suggest: 2,
      },
      {
        key: "r.Shadow.MaxResolution",
        label: "tweaks.catalog.shadowResolution.label",
        desc: "tweaks.catalog.shadowResolution.desc",
        kind: "number",
        min: 512,
        max: 4096,
        step: 512,
        suggest: 2048,
      },
    ],
  },
];

const known = new Set(CATALOG.flatMap((c) => c.items.map((i) => i.key.toLowerCase())));

export function TweaksPage() {
  const { state, run, toast, refresh } = useStore();
  const [tw, setTw] = useState<TweakState | null>(null);
  const [draft, setDraft] = useState<Record<string, string | null>>({});
  const [custom, setCustom] = useState<{ key: string; value: string }[]>([]);
  const [importing, setImporting] = useState(false);
  const [protectionBusy, setProtectionBusy] = useState(false);

  const load = (ts: TweakState) => {
    setTw(ts);
    setDraft({ ...ts.values });
    setCustom(
      Object.entries(ts.values)
        .filter(([k]) => !known.has(k.toLowerCase()))
        .map(([key, value]) => ({ key, value })),
    );
  };

  useEffect(() => {
    run(() => api.getTweaks()).then((ts) => ts && load(ts));
  }, [run]);

  const get = (key: string) => {
    const hit = Object.keys(draft).find((k) => k.toLowerCase() === key.toLowerCase());
    return hit ? draft[hit] : null;
  };
  const set = (key: string, value: string | null) => {
    setDraft((d) => {
      const hit = Object.keys(d).find((k) => k.toLowerCase() === key.toLowerCase()) ?? key;
      return { ...d, [hit]: value };
    });
  };

  const changes = useMemo(() => {
    if (!tw) return {};
    const out: Record<string, string | null> = {};
    const merged: Record<string, string | null> = { ...draft };
    // Custom rows replace all unknown keys.
    for (const k of Object.keys(merged)) if (!known.has(k.toLowerCase())) merged[k] = null;
    for (const c of custom) if (c.key.trim()) merged[c.key.trim()] = c.value.trim();
    for (const [k, v] of Object.entries(merged)) {
      const cur = tw.values[k] ?? null;
      if ((v ?? null) !== cur && !(v === null && cur === null)) out[k] = v;
    }
    return out;
  }, [draft, custom, tw]);
  const dirty = Object.keys(changes).length > 0;

  if (!tw || !state) return <p className="p-8 text-sm text-muted">{t("tweaks.loading")}</p>;

  const save = async () => {
    const ts = await run(() => api.setTweaks(changes), { success: t("tweaks.savedToast") });
    if (ts) load(ts);
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <div className="flex items-start gap-4">
          <div className="flex-1">
            <h1 className="font-display text-3xl font-semibold tracking-wide">{t("shell.nav.tweaks")}</h1>
            <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">
              {t("tweaks.intro.before")} <code className="font-mono text-text">Engine.ini</code> →{" "}
              <code className="font-mono text-text">[SystemSettings]</code>
              {t("tweaks.intro.after")}
            </p>
          </div>
        </div>
        <div className="mt-5 flex items-center gap-4 rounded-md border border-line bg-panel px-4 py-3">
          <div className="min-w-0 flex-1">
            <div className="text-sm font-medium">{t("tweaks.protect.title")}</div>
            <p className="mt-1 text-xs leading-relaxed text-muted">{t("tweaks.protect.hint")}</p>
          </div>
          <Toggle
            label={t("tweaks.protect.title")}
            checked={state.settings.protectEngineIni}
            disabled={protectionBusy}
            onChange={async (protect) => {
              setProtectionBusy(true);
              try {
                const ts = await run(() => api.setEngineIniProtection(protect));
                if (ts) {
                  setTw(ts); // keep draft/custom edits intact when only protection changes
                } else {
                  // Permissions may have changed before persistence failed. Reconcile
                  // actual file state without hiding the error or discarding edits.
                  const actual = await run(() => api.getTweaks());
                  if (actual) setTw(actual);
                }
                await refresh();
              } finally {
                setProtectionBusy(false);
              }
            }}
          />
        </div>
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded-md border border-line bg-panel px-3.5 py-2.5 text-xs">
          <span
            className="min-w-0 flex-1 truncate font-mono text-muted"
            title={tw.configDir ? `${tw.configDir}/Engine.ini` : t("tweaks.configDirUnknown")}
          >
            {tw.configDir ? `${tw.configDir}/Engine.ini` : t("tweaks.configDirUnknown")}
          </span>
          {!tw.engineIniExists && <Badge tone="accent">{t("tweaks.newFile")}</Badge>}
          {tw.readOnly && <Badge tone="info">{t("shell.profile.readOnly")}</Badge>}
          <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} onClick={() => run(() => api.openLocation("config"))}>
            {t("common.action.open")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            icon={<FileDown size={14} />}
            disabled={!tw.engineIniExists}
            onClick={async () => {
              const path = await saveDialog({
                title: t("tweaks.exportTitle"),
                defaultPath: "Engine.ini",
                filters: [{ name: "INI", extensions: ["ini"] }],
              });
              if (path) await run(() => api.exportEngineIni(path), { success: t("tweaks.exported") });
            }}
          >
            {t("tweaks.export")}
          </Button>
          <Button size="sm" variant="ghost" icon={<FileUp size={14} />} onClick={() => setImporting(true)}>
            {t("tweaks.import")}
          </Button>
          {tw.backupExists && (
            <Button
              size="sm"
              variant="ghost"
              icon={<History size={14} />}
              onClick={async () => {
                if (!(await confirmDialog(t("tweaks.resetConfirm"), t("common.action.reset")))) return;
                const ts = await run(() => api.restoreTweaks(), { success: t("tweaks.restored") });
                if (ts) load(ts);
              }}
            >
              {t("tweaks.restore")}
            </Button>
          )}
        </div>

        {CATALOG.map((cat) => (
          <section key={cat.title} className="mt-8">
            <SectionTitle>{t(cat.title)}</SectionTitle>
            <div className="divide-y divide-line rounded-lg border border-line bg-panel">
              {cat.items.map((d) => {
                const value = get(d.key);
                return (
                  <div key={d.key} className="flex items-center gap-4 px-4 py-3.5">
                    <div className="min-w-0 flex-1">
                      <div className="text-sm font-medium">{t(d.label)}</div>
                      <div className="mt-0.5 text-xs leading-relaxed text-muted">{t(d.desc)}</div>
                      <div className="mt-1 font-mono text-[10.5px] text-dim">{d.key}</div>
                    </div>
                    {d.kind === "toggle" ? (
                      <Toggle label={t(d.label)} checked={value === d.on} onChange={(on) => set(d.key, on ? d.on : null)} />
                    ) : (
                      <div className="flex items-center gap-2">
                        {value === null ? (
                          <Button size="sm" onClick={() => set(d.key, String(d.suggest))}>
                            {t("tweaks.set")}
                          </Button>
                        ) : (
                          <>
                            <input
                              type="range"
                              min={d.min}
                              max={d.max}
                              step={d.step}
                              value={Number(value) || d.min}
                              onChange={(e) => set(d.key, e.target.value)}
                              aria-label={t(d.label)}
                              className="w-36 accent-[var(--color-accent)]"
                            />
                            <input
                              value={value}
                              onChange={(e) => set(d.key, e.target.value)}
                              aria-label={t(d.label)}
                              className="h-8 w-20 rounded-md border border-line-strong bg-bg px-2 text-right font-mono text-xs focus:border-accent focus:outline-none"
                            />
                            {d.unit && <span className="text-xs text-dim">{d.unit}</span>}
                            <IconButton label={t("tweaks.resetDefault")} onClick={() => set(d.key, null)}>
                              <RotateCcw size={14} />
                            </IconButton>
                          </>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </section>
        ))}

        <section className="mt-8">
          <SectionTitle
            right={
              <Button size="sm" variant="ghost" icon={<Plus size={14} />} onClick={() => setCustom((c) => [...c, { key: "", value: "" }])}>
                {t("tweaks.custom.add")}
              </Button>
            }
          >
            {t("tweaks.custom.title")}
          </SectionTitle>
          {custom.length === 0 ? (
            <p className="text-xs text-dim">{t("tweaks.custom.empty")}</p>
          ) : (
            <div className="space-y-1.5">
              {custom.map((c, i) => (
                <div key={i} className="flex items-center gap-2">
                  <input
                    value={c.key}
                    placeholder={t("tweaks.custom.keyPlaceholder")}
                    aria-label={t("tweaks.custom.key")}
                    onChange={(e) => setCustom((l) => l.map((x, j) => (j === i ? { ...x, key: e.target.value } : x)))}
                    className="h-8 flex-1 rounded-md border border-line-strong bg-bg px-2.5 font-mono text-xs focus:border-accent focus:outline-none"
                  />
                  <span className="text-dim">=</span>
                  <input
                    value={c.value}
                    placeholder={t("common.label.value")}
                    aria-label={t("common.label.value")}
                    onChange={(e) => setCustom((l) => l.map((x, j) => (j === i ? { ...x, value: e.target.value } : x)))}
                    className="h-8 w-40 rounded-md border border-line-strong bg-bg px-2.5 font-mono text-xs focus:border-accent focus:outline-none"
                  />
                  <IconButton label={t("tweaks.custom.remove")} onClick={() => setCustom((l) => l.filter((_, j) => j !== i))}>
                    <Trash2 size={14} />
                  </IconButton>
                </div>
              ))}
            </div>
          )}
        </section>

        {importing && (
          <Modal
            title={t("tweaks.importTitle")}
            width="max-w-lg"
            onClose={() => setImporting(false)}
            footer={
              <Button variant="ghost" onClick={() => setImporting(false)}>
                {t("common.action.cancel")}
              </Button>
            }
          >
            <p className="text-[13px] leading-relaxed text-muted">{t("tweaks.import.description")}</p>
            <div className="mt-4 grid gap-2">
              {[
                {
                  replace: false,
                  title: "tweaks.import.merge.title" as MessageKey,
                  desc: "tweaks.import.merge.desc" as MessageKey,
                },
                {
                  replace: true,
                  title: "tweaks.import.replace.title" as MessageKey,
                  desc: "tweaks.import.replace.desc" as MessageKey,
                },
              ].map((m) => (
                <button
                  key={m.title}
                  onClick={async () => {
                    const path = await openDialog({
                      title: t("tweaks.import.chooseFile"),
                      filters: [{ name: "INI", extensions: ["ini", "txt"] }],
                    });
                    if (typeof path !== "string") return;
                    setImporting(false);
                    const r = await run(() => api.importEngineIni(path, m.replace));
                    if (r) {
                      load(r.state);
                      toast("success", tp("tweaks.imported", r.entries));
                    }
                  }}
                  className="rounded-lg border border-line-strong bg-raised px-4 py-3 text-left hover:border-accent/60"
                >
                  <div className="text-sm font-medium">{t(m.title)}</div>
                  <div className="mt-0.5 text-xs text-muted">{t(m.desc)}</div>
                </button>
              ))}
            </div>
          </Modal>
        )}

        <div className="sticky bottom-0 mt-8 flex items-center gap-3 border-t border-line bg-bg/95 py-4 backdrop-blur">
          <span className="text-xs text-muted">
            {dirty ? tp("common.state.unsavedChanges", Object.keys(changes).length) : t("common.state.allSaved")}
          </span>
          <Button variant="ghost" className="ml-auto" disabled={!dirty} onClick={() => tw && load(tw)}>
            {t("common.action.discard")}
          </Button>
          <Button
            variant="primary"
            icon={<Save size={16} />}
            disabled={!dirty}
            onClick={() => {
              if (Object.keys(changes).some((k) => !k.includes("."))) toast("info", t("tweaks.cvarHint"));
              save();
            }}
          >
            {t("tweaks.save")}
          </Button>
        </div>
      </div>
    </div>
  );
}
