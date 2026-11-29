import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArchiveRestore,
  ArrowDownCircle,
  ArrowUpCircle,
  ChevronRight,
  ExternalLink,
  FileCode2,
  FolderOpen,
  ListChecks,
  Pencil,
  RefreshCcw,
  Save,
  Settings2,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api, nexusModUrl } from "../api";
import {
  Badge,
  Button,
  Field,
  IconButton,
  Input,
  Modal,
  Toggle,
  confirmDialog,
  formatBytes,
  formatDate,
  kindLabel,
} from "../components/ui";
import { ModFileTree, UnmappedTree } from "../components/ModFileTree";
import type { ConflictReport, ModDetails, ModView } from "../types";
import { ModThumb, useToggleMods } from "./ModsPage";
import { useStore, type ModTab } from "../store";
import { t, tp } from "../i18n";

export function ModDetail({ mod }: { mod: ModView }) {
  const { setSelectedMod, modTab, setModTab } = useStore();
  const tabs: { id: ModTab; label: string }[] = [
    { id: "overview", label: t("mods.tabs.overview") },
    { id: "files", label: t("common.label.files") },
    { id: "config", label: t("mods.tabs.config") },
  ];
  return (
    <aside className="flex w-[440px] shrink-0 flex-col border-l border-line bg-panel">
      <div className="flex items-start gap-3 px-5 pb-3 pt-4">
        <ModThumb mod={mod} size={52} />
        <div className="min-w-0 flex-1">
          <h2 className="font-display text-[22px] font-semibold leading-tight tracking-wide">{mod.name}</h2>
          <div className="mt-0.5 text-xs text-muted">
            {mod.version && <span className="font-mono">v{mod.version.replace(/^v/i, "")}</span>}
            {mod.version && mod.author && " · "}
            {mod.author}
          </div>
        </div>
        <IconButton label={t("mods.detail.close")} onClick={() => setSelectedMod(null)}>
          <X size={17} />
        </IconButton>
      </div>
      <div role="tablist" className="flex gap-1 border-b border-line px-4">
        {tabs.map((item) => (
          <button
            key={item.id}
            role="tab"
            aria-selected={modTab === item.id}
            onClick={() => setModTab(item.id)}
            className={`-mb-px border-b-2 px-2.5 pb-2.5 pt-1 text-sm transition-colors ${
              modTab === item.id ? "border-accent text-text" : "border-transparent text-muted hover:text-text"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {modTab === "overview" && <Overview mod={mod} />}
        {modTab === "files" && <Files mod={mod} />}
        {modTab === "config" && <Config mod={mod} />}
      </div>
    </aside>
  );
}

function Overview({ mod }: { mod: ModView }) {
  const { state, run, setState, setOptionsFor, setSelectedMod, toast } = useStore();
  const [notes, setNotes] = useState(mod.notes);
  const [editing, setEditing] = useState(false);
  const toggleMods = useToggleMods();
  const [report, setReport] = useState<ConflictReport | null>(null);

  useEffect(() => {
    if (!mod.enabled || (mod.conflicts.wins === 0 && mod.conflicts.loses === 0)) return setReport(null);
    api
      .getConflicts()
      .then(setReport)
      .catch(() => setReport(null));
  }, [mod.id, mod.enabled, mod.conflicts.wins, mod.conflicts.loses, mod.priority]);

  const nameOf = (id: string) => state?.mods.find((m) => m.id === id)?.name ?? "?";
  const pairs = report?.pairs.filter((p) => p.winner === mod.id || p.loser === mod.id) ?? [];

  const remove = async () => {
    if (!(await confirmDialog(t("mods.confirm.remove", { name: mod.name }), t("common.action.remove")))) return;
    const s = await run(() => api.removeMod(mod.id));
    if (s) {
      setState(s);
      setSelectedMod(null);
    }
  };

  const reinstall = async () => {
    const file = await open({
      title: t("mods.detail.reinstallTitle", { name: mod.name }),
      filters: [{ name: t("mods.fileFilter"), extensions: ["zip", "7z", "rar", "pak", "utoc", "ucas", "dll", "asi"] }],
    });
    if (typeof file !== "string") return;
    const s = await run(() => api.reinstallMod(mod.id, file), {
      busy: t("mods.busy.replacing"),
      success: t("mods.toast.replaced"),
    });
    if (s) setState(s);
  };

  const reinstallFromDownload = async () => {
    const s = await run(() => api.reinstallFromDownload(mod.id), {
      busy: t("mods.busy.reinstalling"),
      success: t("mods.toast.reinstalled"),
    });
    if (s) setState(s);
  };

  const selectedOptions = mod.layout.groups.map((g) => {
    const chosen = mod.selection[g.id];
    const names = g.options.filter((o) => (chosen ? chosen.includes(o.id) : o.defaultSelected)).map((o) => o.name);
    return { group: g.name, names };
  });

  return (
    <div className="space-y-5 px-5 py-4">
      <div className="flex items-center gap-2">
        <label className="mr-1 flex shrink-0 items-center gap-2 text-sm">
          <Toggle checked={mod.enabled} label={t("common.state.enabled")} onChange={(v) => toggleMods([mod.id], v)} />
          {mod.enabled ? t("common.state.enabled") : t("common.state.disabled")}
        </label>
        {mod.layout.groups.length > 0 && (
          <Button
            size="sm"
            variant={mod.needsSetup ? "primary" : "secondary"}
            icon={<Settings2 size={14} />}
            onClick={() => setOptionsFor(mod.id)}
          >
            {t("mods.badge.options")}
          </Button>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <IconButton label={t("common.label.folder")} onClick={() => run(() => api.openLocation(`mod:${mod.id}`))}>
            <FolderOpen size={15} />
          </IconButton>
          {mod.nexus && (
            <IconButton label="Nexus" onClick={() => run(() => api.openUrl(nexusModUrl(mod.nexus!.modId)))}>
              <ExternalLink size={15} />
            </IconButton>
          )}
          <IconButton label={t("common.action.edit")} onClick={() => setEditing(true)}>
            <Pencil size={15} />
          </IconButton>
        </div>
      </div>

      {mod.update?.available && (
        <div className="flex items-center gap-3 rounded-md border border-info/30 bg-info-soft px-3.5 py-3">
          <Sparkles size={17} className="text-info" />
          <div className="flex-1 text-[13px]">
            {t("mods.detail.updateAvailable")}
            {mod.update.latestVersion && <span className="font-mono"> · v{mod.update.latestVersion}</span>}
          </div>
          <Button
            size="sm"
            onClick={async () => {
              const premium = state?.nexusUser?.isPremium && mod.update?.latestFileId;
              await run(() => api.nexusUpdateMod(mod.id));
              toast("info", premium ? t("mods.detail.updateDownloading") : t("mods.detail.nexusOpened"));
            }}
          >
            {t("common.action.refresh")}
          </Button>
        </div>
      )}

      {mod.summary && <p className="text-[13px] leading-relaxed text-muted">{mod.summary}</p>}

      <dl className="grid grid-cols-[110px_1fr] gap-x-3 gap-y-2 text-[13px]">
        <dt className="text-dim">{t("mods.detail.type")}</dt>
        <dd className="flex flex-wrap gap-1">
          {mod.plan.kinds.length ? (
            mod.plan.kinds.map((k) => (
              <Badge key={k} title={t(kindLabel[k].title)}>
                {t(kindLabel[k].label)}
              </Badge>
            ))
          ) : (
            <span className="text-danger">{t("mods.detail.nothingInstallable")}</span>
          )}
        </dd>
        <dt className="text-dim">{t("mods.detail.priority")}</dt>
        <dd className="font-mono">{mod.priority}</dd>
        <dt className="text-dim">{t("common.label.files")}</dt>
        <dd>
          {mod.plan.files}
          {mod.plan.unmapped.length > 0 && <span className="text-dim"> · {tp("mods.detail.notInstalled", mod.plan.unmapped.length)}</span>}
        </dd>
        {mod.category && (
          <>
            <dt className="text-dim">{t("mods.detail.category")}</dt>
            <dd>{mod.category}</dd>
          </>
        )}
        {mod.layout.fomod && (
          <>
            <dt className="text-dim">{t("mods.detail.installer")}</dt>
            <dd>
              FOMOD
              <span className="text-dim">
                {" · "}
                {mod.layout.groups.length > 0 ? tp("mods.detail.optionGroups", mod.layout.groups.length) : t("mods.detail.withoutOptions")}
              </span>
            </dd>
          </>
        )}
        <dt className="text-dim">{t("mods.detail.installed")}</dt>
        <dd>{formatDate(mod.installedAt)}</dd>
        {mod.updatedAt !== mod.installedAt && (
          <>
            <dt className="text-dim">{t("mods.detail.updated")}</dt>
            <dd>{formatDate(mod.updatedAt)}</dd>
          </>
        )}
        {mod.archiveName && (
          <>
            <dt className="text-dim">{t("mods.detail.source")}</dt>
            <dd className="truncate font-mono text-xs" title={mod.archiveName}>
              {mod.archiveName}
            </dd>
          </>
        )}
        {mod.nexus && (
          <>
            <dt className="text-dim">{t("mods.detail.nexusId")}</dt>
            <dd className="font-mono text-xs">
              {mod.nexus.modId}
              {mod.nexus.fileId && <span className="text-dim"> / {t("mods.detail.nexusFile", { id: mod.nexus.fileId })}</span>}
            </dd>
          </>
        )}
      </dl>

      {selectedOptions.length > 0 && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">{t("mods.detail.selectedOptions")}</h3>
          <ul className="space-y-1.5 text-[13px]">
            {selectedOptions.map((o, i) => (
              <li key={i} className="flex gap-2">
                <span className="text-dim">{t(o.group)}:</span>
                <span>{o.names.length ? o.names.join(", ") : <em className="text-dim">{t("mods.detail.none")}</em>}</span>
              </li>
            ))}
          </ul>
        </div>
      )}

      {pairs.length > 0 && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">{t("conflicts.title")}</h3>
          <ul className="space-y-1.5 text-[13px]">
            {pairs.map((p) => {
              const wins = p.winner === mod.id;
              return (
                <li key={`${p.winner}-${p.loser}-${p.kind}`} className="flex items-center gap-2">
                  {wins ? (
                    <ArrowUpCircle size={14} className="shrink-0 text-ok" />
                  ) : (
                    <ArrowDownCircle size={14} className="shrink-0 text-danger" />
                  )}
                  <span className="min-w-0 truncate">
                    {wins ? t("mods.detail.overrides") : t("mods.detail.overriddenBy")}{" "}
                    <strong className="font-medium">{nameOf(wins ? p.loser : p.winner)}</strong>
                  </span>
                  <span className="ml-auto shrink-0 font-mono text-xs text-dim">{p.count}</span>
                </li>
              );
            })}
          </ul>
        </div>
      )}

      <div>
        <h3 className="label-caps mb-2 text-xs text-dim">{t("mods.detail.notes")}</h3>
        <textarea
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={async () => {
            if (notes === mod.notes) return;
            const s = await run(() => api.updateMod(mod.id, { notes }));
            if (s) setState(s);
          }}
          rows={3}
          placeholder={t("mods.detail.notesPlaceholder")}
          className="w-full resize-y rounded-md border border-line-strong bg-bg px-3 py-2 text-[13px] placeholder:text-dim focus:border-accent focus:outline-none"
        />
      </div>

      <div className="flex flex-wrap items-center gap-2 border-t border-line pt-4">
        <Button size="sm" icon={<RefreshCcw size={14} />} onClick={reinstall}>
          {t("mods.detail.newVersion")}
        </Button>
        {mod.archiveName && (
          <Button size="sm" icon={<ArchiveRestore size={14} />} onClick={reinstallFromDownload}>
            {t("mods.detail.reinstallFromDownload")}
          </Button>
        )}
        <Button size="sm" variant="danger" icon={<Trash2 size={14} />} onClick={remove} className="ml-auto shrink-0">
          {t("common.action.remove")}
        </Button>
      </div>

      {editing && <EditDialog mod={mod} onClose={() => setEditing(false)} />}
    </div>
  );
}

function EditDialog({ mod, onClose }: { mod: ModView; onClose: () => void }) {
  const { run, setState } = useStore();
  const [name, setName] = useState(mod.name);
  const [version, setVersion] = useState(mod.version ?? "");
  const [category, setCategory] = useState(mod.category ?? "");
  const [nexusId, setNexusId] = useState(mod.nexus ? String(mod.nexus.modId) : "");
  const save = async () => {
    const id = parseInt(nexusId, 10);
    const s = await run(() =>
      api.updateMod(mod.id, {
        name,
        version,
        category,
        nexusModId: nexusId.trim() === "" ? 0 : Number.isFinite(id) && id !== mod.nexus?.modId ? id : undefined,
      }),
    );
    if (s) {
      setState(s);
      onClose();
    }
  };
  return (
    <Modal
      title={t("mods.detail.editTitle")}
      onClose={onClose}
      width="max-w-lg"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="primary" onClick={save}>
            {t("common.action.save")}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <Field label={t("common.label.name")}>
          <Input value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label={t("common.label.version")}>
            <Input value={version} onChange={(e) => setVersion(e.target.value)} />
          </Field>
          <Field label={t("mods.detail.category")}>
            <Input value={category} onChange={(e) => setCategory(e.target.value)} placeholder={t("mods.detail.categoryPlaceholder")} />
          </Field>
        </div>
        <Field label={t("mods.detail.nexusModId")} hint={t("mods.detail.nexusIdHint")}>
          <Input value={nexusId} onChange={(e) => setNexusId(e.target.value.replace(/\D/g, ""))} inputMode="numeric" />
        </Field>
      </div>
    </Modal>
  );
}

function useDetails(id: string) {
  const { run, state } = useStore();
  const [details, setDetails] = useState<ModDetails | null>(null);
  const mod = state?.mods.find((m) => m.id === id);
  // Re-read when options or order change.
  const key = `${JSON.stringify(mod?.selection)}|${JSON.stringify(mod?.excludedFiles)}|${JSON.stringify(mod?.dllTargets)}|${JSON.stringify(mod?.forcedFiles)}|${JSON.stringify(mod?.forcedDirs)}|${mod?.priority}|${mod?.updatedAt}`;
  useEffect(() => {
    run(() => api.modDetails(id)).then((d) => d && setDetails(d));
  }, [id, run, key]);
  return details;
}

function Files({ mod }: { mod: ModView }) {
  const { run, setState, state: appState, toast } = useStore();
  const details = useDetails(mod.id);
  const [openPak, setOpenPak] = useState<string | null>(null);
  const [showPaks, setShowPaks] = useState(false);
  const [targetEditor, setTargetEditor] = useState<{ kind: "file" | "dir"; logical: string; target: string } | null>(null);
  const excludedRef = useRef(new Set(mod.excludedFiles ?? []));
  useEffect(() => {
    excludedRef.current = new Set(mod.excludedFiles ?? []);
  }, [mod.excludedFiles]);
  const forcedFilesRef = useRef(new Map(Object.entries(mod.forcedFiles ?? {})));
  useEffect(() => {
    forcedFilesRef.current = new Map(Object.entries(mod.forcedFiles ?? {}));
  }, [mod.forcedFiles]);
  const forcedDirsRef = useRef(new Map(Object.entries(mod.forcedDirs ?? {})));
  useEffect(() => {
    forcedDirsRef.current = new Map(Object.entries(mod.forcedDirs ?? {}));
  }, [mod.forcedDirs]);
  useEffect(() => {
    setOpenPak(null);
    setShowPaks(false);
  }, [mod.id]);
  if (!details) return <p className="px-5 py-4 text-sm text-muted">{t("common.state.loading")}</p>;
  const excludedCount = details.files.filter((file) => file.excluded).length;
  const kinds = [...new Set(details.files.map((file) => file.kind))];
  const setExcludedMany = async (logicals: string[], excluded: boolean) => {
    for (const logical of logicals) {
      if (excluded) excludedRef.current.add(logical);
      else excludedRef.current.delete(logical);
    }
    const state = await run(() => api.updateMod(mod.id, { excludedFiles: [...excludedRef.current] }), {
      success: t("mods.files.savedSelection"),
    });
    if (state) setState(state);
    else excludedRef.current = new Set(mod.excludedFiles ?? []);
  };
  const setExcluded = (logical: string, excluded: boolean) => setExcludedMany([logical], excluded);
  const resetExclusions = async () => {
    excludedRef.current.clear();
    const state = await run(() => api.updateMod(mod.id, { excludedFiles: [] }), {
      success: t("mods.files.exclusionsReset"),
    });
    if (state) setState(state);
    else excludedRef.current = new Set(mod.excludedFiles ?? []);
  };
  const setInjection = async (logical: string, original: string, name: string) => {
    if (name) {
      const ok = await confirmDialog(
        t("mods.files.injectionConfirm", {
          file: original,
          name,
        }),
        t("mods.files.renameAnyway"),
      );
      if (!ok) return;
    }
    const next = { ...(mod.dllTargets ?? {}) };
    if (name) next[logical] = name;
    else delete next[logical];
    const state = await run(() => api.updateMod(mod.id, { dllTargets: next }), {
      success: t("mods.files.dllTargetSaved"),
    });
    if (state) setState(state);
  };
  const defaultTarget = (logical: string) => (logical.toLowerCase().startsWith("stalker2/") ? logical : `Stalker2/${logical}`);
  const saveForced = async () => {
    const state = await run(
      () =>
        api.updateMod(mod.id, {
          forcedFiles: Object.fromEntries(forcedFilesRef.current),
          forcedDirs: Object.fromEntries(forcedDirsRef.current),
        }),
      { success: t("mods.files.targetSaved") },
    );
    if (state) {
      setState(state);
    } else {
      forcedFilesRef.current = new Map(Object.entries(mod.forcedFiles ?? {}));
      forcedDirsRef.current = new Map(Object.entries(mod.forcedDirs ?? {}));
    }
  };
  const toggleForcedFile = (logical: string, selected: boolean) => {
    if (selected) {
      // Empty value means "derive the target"; keep explicit targets untouched.
      if (!forcedFilesRef.current.has(logical)) forcedFilesRef.current.set(logical, "");
    } else {
      forcedFilesRef.current.delete(logical);
    }
    return saveForced();
  };
  const toggleForcedDir = (logical: string, selected: boolean) => {
    if (selected) {
      if (!forcedDirsRef.current.has(logical)) {
        const row = details.unmappedDirs.find((dir) => dir.logical === logical);
        forcedDirsRef.current.set(logical, row?.target ?? defaultTarget(logical));
      }
    } else {
      forcedDirsRef.current.delete(logical);
    }
    return saveForced();
  };
  const chooseTargetFolder = async () => {
    if (!targetEditor || !appState?.game?.path) return;
    const folder = await open({ directory: true, multiple: false, defaultPath: appState.game.path });
    if (typeof folder !== "string") return;
    const root = appState.game.path.replace(/\\/g, "/").replace(/\/+$/, "");
    const dir = folder.replace(/\\/g, "/").replace(/\/+$/, "");
    const rootCmp = appState.isLinux ? root : root.toLowerCase();
    const dirCmp = appState.isLinux ? dir : dir.toLowerCase();
    if (dirCmp !== rootCmp && !dirCmp.startsWith(`${rootCmp}/`)) {
      toast("error", t("mods.files.outsideGameFolder"));
      return;
    }
    const relative = dirCmp === rootCmp ? "" : dir.slice(root.length + 1);
    if (!relative) {
      toast("error", t("mods.files.outsideGameFolder"));
      return;
    }
    // The picker chooses the parent folder; append the logical folder or file
    // name so the selected item itself ends up inside it.
    const name = targetEditor.logical.replace(/\\/g, "/").split("/").filter(Boolean).pop() ?? targetEditor.logical;
    setTargetEditor({ ...targetEditor, target: `${relative}/${name}` });
  };
  return (
    <div className="space-y-5 px-5 py-4">
      <p className="text-xs text-dim">{t("mods.files.storageSize", { size: formatBytes(details.size) })}</p>
      <div>
        <div className="mb-2 flex flex-wrap items-center gap-2">
          <h3 className="label-caps text-xs text-dim">
            {t("common.label.files")} ({details.files.length})
          </h3>
          {kinds.map((kind) => (
            <Badge key={kind}>{t(kindLabel[kind].label)}</Badge>
          ))}
          {excludedCount > 0 && (
            <>
              <Badge tone="danger">{tp("mods.files.excluded", excludedCount)}</Badge>
              <Button size="sm" variant="ghost" className="ml-auto" onClick={resetExclusions}>
                {t("mods.files.resetExclusions")}
              </Button>
            </>
          )}
        </div>
        <p className="mb-2 text-xs leading-relaxed text-muted" title={t("mods.files.excludedHint")}>
          {t("mods.files.excludedHintShort")}
        </p>
        <div className="rounded-lg border border-line bg-bg p-1.5">
          <ModFileTree
            files={details.files}
            onToggleFile={setExcluded}
            onToggleFiles={setExcludedMany}
            renderFileExtra={(f) =>
              f.rootDll && !f.excluded ? (
                <div className="flex flex-wrap items-center gap-2">
                  <span className="shrink-0 text-[11px] text-muted">{t("mods.files.injectAs")}</span>
                  <select
                    value={f.injectionName ?? ""}
                    onChange={(e) => setInjection(f.logical, f.logical.split("/").pop() ?? f.logical, e.target.value)}
                    aria-label={t("mods.files.injectionLabel")}
                    title={t("mods.files.injectionTitle")}
                    className="h-7 max-w-[220px] rounded-md border border-line-strong bg-bg pl-2 pr-7 font-mono text-[11px] text-text focus:border-accent focus:outline-none"
                  >
                    <option value="">{t("mods.files.original", { name: f.logical.split("/").pop() ?? f.logical })}</option>
                    {f.injectionOptions.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </select>
                  {f.injectionName && <Badge tone="accent">{t("mods.files.renamed")}</Badge>}
                </div>
              ) : null
            }
          />
        </div>
      </div>
      {(details.unmapped.length > 0 || details.unmappedDirs.length > 0) && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">
            {t("mods.files.notInstalled", { n: details.unmapped.length + details.unmappedDirs.length })}
          </h3>
          <p className="mb-2 text-xs leading-relaxed text-muted">{t("mods.files.unmappedHint")}</p>
          <p className="mb-2 text-xs leading-relaxed text-muted">{t("mods.files.forcedHint")}</p>
          <p className="mb-2 text-xs leading-relaxed text-dim">{t("mods.files.dirTargetHint")}</p>
          <div className="rounded-lg border border-line/70 bg-bg/50 p-1.5">
            <UnmappedTree
              files={details.unmapped}
              dirs={details.unmappedDirs}
              onToggleFile={toggleForcedFile}
              onToggleDir={toggleForcedDir}
              onEditFile={(file) => setTargetEditor({ kind: "file", logical: file.logical, target: file.target })}
              onEditDir={(dir) => setTargetEditor({ kind: "dir", logical: dir.logical, target: dir.target })}
            />
          </div>
        </div>
      )}
      {targetEditor && (
        <Modal
          title={targetEditor.kind === "dir" ? t("common.action.changeTarget") : t("mods.files.changeTargetPath")}
          onClose={() => setTargetEditor(null)}
          width="max-w-lg"
          footer={
            <>
              <Button variant="ghost" onClick={() => setTargetEditor(null)}>
                {t("common.action.cancel")}
              </Button>
              <Button
                variant="primary"
                disabled={!targetEditor.target.trim()}
                onClick={() => {
                  const target = targetEditor.target.trim();
                  if (!target) return;
                  if (targetEditor.kind === "dir") forcedDirsRef.current.set(targetEditor.logical, target);
                  else forcedFilesRef.current.set(targetEditor.logical, target);
                  setTargetEditor(null);
                  void saveForced();
                }}
              >
                {t("common.action.save")}
              </Button>
            </>
          }
        >
          <div className="space-y-4">
            <p className="break-all font-mono text-xs text-muted">{targetEditor.logical}</p>
            <Field
              label={targetEditor.kind === "dir" ? t("mods.files.targetDir") : t("mods.files.targetPath")}
              hint={targetEditor.kind === "dir" ? t("mods.files.targetDirHint") : t("mods.files.targetPathHint")}
            >
              <div className="flex gap-2">
                <Input
                  value={targetEditor.target}
                  onChange={(e) => setTargetEditor({ ...targetEditor, target: e.target.value })}
                  autoFocus
                />
                <Button icon={<FolderOpen size={15} />} onClick={chooseTargetFolder} disabled={!appState?.game?.path}>
                  {t("mods.files.chooseFolder")}
                </Button>
              </div>
            </Field>
            {targetEditor.kind === "file" && <p className="text-xs leading-relaxed text-info">{t("mods.files.looseCfgHint")}</p>}
          </div>
        </Modal>
      )}
      {details.paks.length > 0 && (
        <div>
          <button
            type="button"
            onClick={() => setShowPaks((open) => !open)}
            aria-expanded={showPaks}
            className="mb-2 flex w-full items-center gap-1.5 text-left"
          >
            <ChevronRight size={14} className={`shrink-0 text-dim transition-transform ${showPaks ? "rotate-90" : ""}`} />
            <span className="label-caps text-xs text-dim">
              {t("mods.files.pakContent")} ({details.paks.length})
            </span>
          </button>
          {showPaks &&
            details.paks.map((p) => (
              <div key={p.file} className="mb-1.5 rounded-md border border-line">
                <button
                  onClick={() => setOpenPak(openPak === p.file ? null : p.file)}
                  className="flex w-full items-center gap-2 px-2.5 py-2 text-left"
                  aria-expanded={openPak === p.file}
                >
                  <ChevronRight size={14} className={`text-dim transition-transform ${openPak === p.file ? "rotate-90" : ""}`} />
                  <span className="min-w-0 flex-1 truncate font-mono text-xs">{p.file}</span>
                  <span className="font-mono text-[11px] text-dim">
                    {p.error ? t("common.state.error") : tp("mods.files.assets", p.assets.length)}
                  </span>
                </button>
                {openPak === p.file && (
                  <div className="max-h-72 overflow-y-auto border-t border-line px-3 py-2">
                    {p.error && <p className="text-xs text-danger">{p.error}</p>}
                    {p.assets.map((a) => (
                      <div key={a} className="truncate font-mono text-[11px] leading-5 text-muted" title={a}>
                        {a}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ))}
        </div>
      )}
    </div>
  );
}

function Config({ mod }: { mod: ModView }) {
  const { run, setState, toast, setMcmFilter, setPage } = useStore();
  const details = useDetails(mod.id);
  const [file, setFile] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [original, setOriginal] = useState("");

  useEffect(() => {
    if (!file) return;
    run(() => api.readModFile(mod.id, file)).then((content) => {
      if (content !== undefined) {
        setText(content);
        setOriginal(content);
      }
    });
  }, [file, mod.id, run]);

  const mcmLink = (
    <div className="mb-4 flex items-center gap-3 rounded-md border border-line bg-bg px-3 py-2.5 text-[13px]">
      <ListChecks size={16} className="shrink-0 text-accent" />
      <span className="flex-1 text-muted">{t("mods.config.mcmHint")}</span>
      <Button
        size="sm"
        onClick={() => {
          setMcmFilter(mod.name.split(/[\s-]+/)[0]);
          setPage("mcm");
        }}
      >
        {t("mods.config.mcmSettings")}
      </Button>
    </div>
  );
  if (!details) return <p className="px-5 py-4 text-sm text-muted">{t("common.state.loading")}</p>;
  if (details.configFiles.length === 0) {
    return (
      <div className="px-5 py-4">
        {mcmLink}
        <div className="text-[13px] leading-relaxed text-muted">
          <FileCode2 size={28} className="mb-3 text-dim" />
          {t("mods.config.none")}
        </div>
      </div>
    );
  }
  const dirty = text !== original;
  return (
    <div className="flex h-full flex-col px-5 py-4">
      {mcmLink}
      <select
        value={file ?? ""}
        onChange={(e) => setFile(e.target.value || null)}
        aria-label={t("mods.config.fileLabel")}
        className="h-9 w-full rounded-md border border-line-strong bg-bg pl-2 pr-8 font-mono text-xs text-text focus:border-accent focus:outline-none"
      >
        <option value="">{t("mods.config.chooseFile")}</option>
        {details.configFiles.map((f) => (
          <option key={f} value={f}>
            {f}
          </option>
        ))}
      </select>
      {file && (
        <>
          <textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            spellCheck={false}
            aria-label={t("mods.config.fileContent")}
            className="mt-3 min-h-80 flex-1 resize-none rounded-md border border-line-strong bg-bg p-3 font-mono text-[12px] leading-5 focus:border-accent focus:outline-none"
          />
          <div className="mt-3 flex items-center gap-2">
            <span className="text-xs text-dim">{dirty ? t("mods.config.unsaved") : t("mods.config.saved")}</span>
            <Button size="sm" variant="ghost" className="ml-auto" disabled={!dirty} onClick={() => setText(original)}>
              {t("mods.config.discard")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              icon={<Save size={14} />}
              disabled={!dirty}
              onClick={async () => {
                const s = await run(() => api.writeModFile(mod.id, file, text));
                if (s) {
                  setState(s);
                  setOriginal(text);
                  toast("success", s.pending ? t("mods.config.savedApply") : t("mods.config.savedDone"));
                }
              }}
            >
              {t("common.action.save")}
            </Button>
          </div>
        </>
      )}
    </div>
  );
}
