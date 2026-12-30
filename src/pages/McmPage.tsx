import { useEffect, useMemo, useState } from "react";
import { ExternalLink, FileWarning, FolderOpen, History, ListChecks, Pencil, RefreshCw, Save, Search } from "lucide-react";
import { api, NEXUS_GAME_URL } from "../api";
import { useStore } from "../store";
import { KeyCapture, KeyChip } from "../components/KeyCapture";
import {
  Button,
  Checkbox,
  Empty,
  IconButton,
  Input,
  PageHeader,
  Panel,
  SectionTitle,
  TextButton,
  Toggle,
  formatDate,
} from "../components/ui";
import { confirmDialog } from "../components/ConfirmDialog";
import { Select } from "../components/Select";
import type { SaveFileInfo, SaveLeaf, SaveView } from "../types";
import { t, tp } from "../i18n";

type Draft = Record<string, boolean | number | string>;

function groupKey(l: SaveLeaf) {
  return l.path.filter((p) => p !== "").join(" › ") || t("mcm.group.general");
}

export function McmPage() {
  const { state, run, setState, mcmFilter, setMcmFilter, setPage, toast } = useStore();
  const [files, setFiles] = useState<SaveFileInfo[] | null>(null);
  const [dir, setDir] = useState<string | null>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const [view, setView] = useState<SaveView | null>(null);
  const [draft, setDraft] = useState<Draft>({});
  const [keyLeaf, setKeyLeaf] = useState<SaveLeaf | null>(null);
  const [showText, setShowText] = useState(false);
  const [loadError, setLoadError] = useState(false);

  const loadList = async () => {
    const r = await run(() => api.listSaves());
    if (!r) {
      setFiles([]);
      return;
    }
    setFiles(r.files);
    setDir(r.dir);
    if (!current && r.files.length) setCurrent(r.files[0].path);
  };
  useEffect(() => {
    loadList();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const readCurrent = async () => {
    if (!current) return;
    setView(null);
    setDraft({});
    setLoadError(false);
    const v = await run(() => api.readSave(current));
    if (v) setView(v);
    else setLoadError(true);
  };

  useEffect(() => {
    readCurrent();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current]);

  const visible = useMemo(() => {
    const q = mcmFilter.trim().toLowerCase();
    const leaves = (view?.leaves ?? []).filter((l) => showText || l.kind !== "string" || l.label.toLowerCase().includes("value"));
    const map = new Map<string, SaveLeaf[]>();
    for (const l of leaves) {
      const g = groupKey(l);
      if (q && !`${g} ${l.label}`.toLowerCase().includes(q)) continue;
      map.set(g, [...(map.get(g) ?? []), l]);
    }
    return [...map];
  }, [view, mcmFilter, showText]);

  if (!state) return null;
  const mcm = state.tools.mcm;
  const showTextLabel = t("mcm.showText");
  const value = (l: SaveLeaf) => (l.pointer in draft ? draft[l.pointer] : l.value);
  const dirty = Object.keys(draft).length;

  const save = async () => {
    if (!current) return;
    const edits = Object.entries(draft).map(([pointer, v]) => ({ pointer, value: v }));
    const v = await run(() => api.writeSave(current, edits), {
      success: t("mcm.savedToast"),
    });
    if (v) {
      setView(v);
      setDraft({});
    }
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <PageHeader
          title={t("shell.nav.modSettings")}
          description={
            <>
              {t("mcm.intro.before")} <strong className="text-text-primary">Mod Configuration Menu (MCM)</strong>{" "}
              {t("mcm.intro.after")}
            </>
          }
        />

        <Panel className="mt-5 flex flex-wrap items-center gap-3 px-4! py-3!">
          <div className="min-w-0 flex-1">
            <div className="type-ui-label-strong">Mod Configuration Menu</div>
            <div className="type-ui-caption text-text-secondary">
              {mcm.modId ? (mcm.enabled ? t("mcm.status.enabled") : t("mcm.status.disabled")) : t("mcm.status.missing")}
            </div>
          </div>
          {mcm.modId ? (
            <Toggle
              label={t("mcm.toggle")}
              checked={mcm.enabled}
              onChange={async (v) => {
                const s = await run(() => api.setToolEnabled("mcm", v));
                if (s) {
                  setState(s);
                  toast("info", t("mcm.toast.applyHint"));
                }
              }}
            />
          ) : (
            <Button
              size="sm"
              icon={<ExternalLink size={14} />}
              onClick={() => run(() => api.openUrl(`${NEXUS_GAME_URL}/search/?gsearch=Mod%20Configuration%20Menu`))}
            >
              {t("mcm.searchNexus")}
            </Button>
          )}
        </Panel>

        {files === null ? (
          <p className="mt-8 type-ui-body text-text-secondary">{t("common.state.loading")}</p>
        ) : files.length === 0 ? (
          <Empty icon={<ListChecks size={44} />} title={t("mcm.empty.title")}>
            {t("mcm.empty.body")}
            <br />
            <span className="block max-w-full truncate type-mono-code-path text-text-tertiary" title={dir ?? undefined}>
              {dir}
            </span>
          </Empty>
        ) : (
          <>
            <div className="mt-6 flex flex-wrap items-center gap-2">
              <Select
                className="min-w-0"
                ariaLabel={t("mcm.settingsFile")}
                value={current ?? ""}
                onChange={setCurrent}
                options={files.map((f) => ({ value: f.path, label: `${f.name} · ${formatDate(f.modified)}` }))}
              />
              <IconButton label={t("mcm.reload")} size="md" onClick={readCurrent}>
                <RefreshCw size={15} />
              </IconButton>
              <Input
                size="md"
                leadingIcon={<Search size={15} />}
                className="ml-auto w-64"
                value={mcmFilter}
                onChange={(e) => setMcmFilter(e.target.value)}
                placeholder={t("mcm.filterPlaceholder")}
                aria-label={t("mcm.filterLabel")}
              />
              <span
                className="flex cursor-pointer items-center gap-2 type-ui-caption text-text-secondary"
                onClick={() => setShowText((value) => !value)}
              >
                <Checkbox checked={showText} onChange={setShowText} label={showTextLabel} />
                <span>{showTextLabel}</span>
              </span>
            </div>

            {dir && (
              <div className="mt-2 flex flex-wrap items-center gap-2 type-ui-caption text-text-secondary">
                <span className="min-w-0 truncate type-mono-code-path text-text-tertiary" title={dir}>
                  {dir}
                </span>
                <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} onClick={() => run(() => api.openFolder(dir))}>
                  {t("common.action.openFolder")}
                </Button>
                <span className="text-text-tertiary">{t("mcm.folderHint")}</span>
              </div>
            )}

            {loadError ? (
              <Empty icon={<FileWarning size={40} />} title={t("mcm.error.title")}>
                {t("mcm.error.body")}
              </Empty>
            ) : !view ? (
              <p className="mt-6 type-ui-body text-text-secondary">{t("mcm.reading")}</p>
            ) : visible.length === 0 ? (
              <Empty icon={<FileWarning size={40} />} title={t("mcm.noMatches")} />
            ) : (
              <div className="mt-5 space-y-5">
                {visible.map(([group, leaves]) => (
                  <section key={group}>
                    <SectionTitle truncate>
                      <span title={group}>{group}</span>
                    </SectionTitle>
                    <Panel className="divide-y divide-border-subtle p-0!">
                      {leaves.map((l) => {
                        const v = value(l);
                        const changed = l.pointer in draft;
                        return (
                          <div key={l.pointer} className="flex items-center gap-4 px-4 py-2.5">
                            <div className="min-w-0 flex-1 type-ui-body">
                              {l.label}
                              {changed && <span className="ml-2 type-ui-caption text-accent">{t("mcm.changed")}</span>}
                            </div>
                            {l.kind === "bool" && (
                              <Toggle
                                label={l.label}
                                checked={Boolean(v)}
                                onChange={(nv) => setDraft((d) => ({ ...d, [l.pointer]: nv }))}
                              />
                            )}
                            {(l.kind === "int" || l.kind === "float") && (
                              <Input
                                size="sm"
                                type="number"
                                step={l.kind === "int" ? 1 : "any"}
                                value={String(v)}
                                aria-label={l.label}
                                onChange={(e) =>
                                  setDraft((d) => ({ ...d, [l.pointer]: e.target.value === "" ? 0 : Number(e.target.value) }))
                                }
                                className="max-w-32 text-right font-mono"
                              />
                            )}
                            {l.kind === "string" && (
                              <Input
                                size="sm"
                                value={String(v)}
                                aria-label={l.label}
                                onChange={(e) => setDraft((d) => ({ ...d, [l.pointer]: e.target.value }))}
                                className="max-w-56 font-mono"
                              />
                            )}
                            {l.kind === "key" && (
                              <>
                                <KeyChip k={String(v)} />
                                <IconButton label={t("keys.changeKey")} onClick={() => setKeyLeaf(l)}>
                                  <Pencil size={14} />
                                </IconButton>
                              </>
                            )}
                          </div>
                        );
                      })}
                    </Panel>
                  </section>
                ))}
              </div>
            )}

            <div className="sticky bottom-0 mt-8 flex items-center gap-3 border-t border-border-subtle bg-canvas/95 py-4 backdrop-blur">
              <span className="type-ui-caption text-text-secondary">{dirty ? tp("common.state.unsavedChanges", dirty) : t("common.state.allSaved")}</span>
              <Button
                variant="ghost"
                size="sm"
                icon={<History size={14} />}
                onClick={async () => {
                  if (!current || !(await confirmDialog(t("mcm.resetConfirm"), t("common.action.reset")))) return;
                  const v = await run(() => api.restoreSave(current), { success: t("mcm.restored") });
                  if (v) {
                    setView(v);
                    setDraft({});
                  }
                }}
              >
                {t("mcm.restore")}
              </Button>
              <Button variant="ghost" className="ml-auto" disabled={!dirty} onClick={() => setDraft({})}>
                {t("common.action.discard")}
              </Button>
              <Button variant="primary" icon={<Save size={16} />} disabled={!dirty} onClick={save}>
                {t("common.action.save")}
              </Button>
            </div>
          </>
        )}
        <p className="mt-4 type-ui-caption text-text-tertiary">
          {t("mcm.tip.before")}{" "}
          <TextButton size="sm" onClick={() => setPage("keybinds")}>
            {t("shell.nav.keybinds")}
          </TextButton>
          .
        </p>
      </div>
      {keyLeaf && (
        <KeyCapture
          title={keyLeaf.label}
          source="mcm"
          style="fkey"
          allowModifiers={false}
          onClose={() => setKeyLeaf(null)}
          onDone={(k) => {
            setDraft((d) => ({ ...d, [keyLeaf.pointer]: k }));
            setKeyLeaf(null);
          }}
        />
      )}
    </div>
  );
}
