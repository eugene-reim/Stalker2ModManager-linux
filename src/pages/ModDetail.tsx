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
import { t } from "../i18n";

export function ModDetail({ mod }: { mod: ModView }) {
  const { setSelectedMod, modTab, setModTab } = useStore();
  const tabs: { id: ModTab; label: string }[] = [
    { id: "overview", label: t("Übersicht") },
    { id: "files", label: t("Dateien") },
    { id: "config", label: t("Konfiguration") },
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
        <IconButton label={t("Details schließen")} onClick={() => setSelectedMod(null)}>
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
    if (
      !(await confirmDialog(
        t(
          "„{name}“ aus S2MM entfernen? Die Dateien der Mod werden gelöscht. Klicke danach auf „Anwenden“, um sie auch aus dem Spiel zu entfernen.",
          { name: mod.name },
        ),
        t("common.action.remove"),
      ))
    )
      return;
    const s = await run(() => api.removeMod(mod.id));
    if (s) {
      setState(s);
      setSelectedMod(null);
    }
  };

  const reinstall = async () => {
    const file = await open({
      title: t("Neue Version von „{name}“ wählen", { name: mod.name }),
      filters: [{ name: "Mods", extensions: ["zip", "7z", "rar", "pak", "utoc", "ucas", "dll", "asi"] }],
    });
    if (typeof file !== "string") return;
    const s = await run(() => api.reinstallMod(mod.id, file), {
      busy: t("Mod wird ersetzt …"),
      success: t("Mod ersetzt – Optionen und Reihenfolge wurden beibehalten."),
    });
    if (s) setState(s);
  };

  const reinstallFromDownload = async () => {
    const s = await run(() => api.reinstallFromDownload(mod.id), {
      busy: t("Mod wird aus dem Archiv neu installiert …"),
      success: t("Mod aus dem Archiv neu installiert."),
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
          <Toggle checked={mod.enabled} label={t("Aktiv")} onChange={(v) => toggleMods([mod.id], v)} />
          {mod.enabled ? t("Aktiv") : t("Inaktiv")}
        </label>
        {mod.layout.groups.length > 0 && (
          <Button
            size="sm"
            variant={mod.needsSetup ? "primary" : "secondary"}
            icon={<Settings2 size={14} />}
            onClick={() => setOptionsFor(mod.id)}
          >
            {t("Optionen")}
          </Button>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <IconButton label={t("Ordner")} onClick={() => run(() => api.openLocation(`mod:${mod.id}`))}>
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
            {t("Update verfügbar")}
            {mod.update.latestVersion && <span className="font-mono"> · v{mod.update.latestVersion}</span>}
          </div>
          <Button
            size="sm"
            onClick={async () => {
              const premium = state?.nexusUser?.isPremium && mod.update?.latestFileId;
              await run(() => api.nexusUpdateMod(mod.id));
              toast(
                "info",
                premium ? t("Update wird heruntergeladen …") : t("Nexus geöffnet – nutze dort „Mod Manager Download“ für die neue Datei."),
              );
            }}
          >
            {t("common.action.refresh")}
          </Button>
        </div>
      )}

      {mod.summary && <p className="text-[13px] leading-relaxed text-muted">{mod.summary}</p>}

      <dl className="grid grid-cols-[110px_1fr] gap-x-3 gap-y-2 text-[13px]">
        <dt className="text-dim">{t("Typ")}</dt>
        <dd className="flex flex-wrap gap-1">
          {mod.plan.kinds.length ? (
            mod.plan.kinds.map((k) => (
              <Badge key={k} title={t(kindLabel[k].title)}>
                {t(kindLabel[k].label)}
              </Badge>
            ))
          ) : (
            <span className="text-danger">{t("Nichts Installierbares gefunden")}</span>
          )}
        </dd>
        <dt className="text-dim">{t("Priorität")}</dt>
        <dd className="font-mono">{mod.priority}</dd>
        <dt className="text-dim">{t("Dateien")}</dt>
        <dd>
          {mod.plan.files}
          {mod.plan.unmapped.length > 0 && (
            <span className="text-dim"> · {t("{n} nicht installiert", { n: mod.plan.unmapped.length })}</span>
          )}
        </dd>
        {mod.category && (
          <>
            <dt className="text-dim">{t("Kategorie")}</dt>
            <dd>{mod.category}</dd>
          </>
        )}
        {mod.layout.fomod && (
          <>
            <dt className="text-dim">{t("Installationsprogramm")}</dt>
            <dd>
              FOMOD
              <span className="text-dim">
                {" · "}
                {mod.layout.groups.length > 0 ? t("{n} Optionsgruppen", { n: mod.layout.groups.length }) : t("ohne Optionen")}
              </span>
            </dd>
          </>
        )}
        <dt className="text-dim">{t("Installiert")}</dt>
        <dd>{formatDate(mod.installedAt)}</dd>
        {mod.updatedAt !== mod.installedAt && (
          <>
            <dt className="text-dim">{t("Aktualisiert")}</dt>
            <dd>{formatDate(mod.updatedAt)}</dd>
          </>
        )}
        {mod.archiveName && (
          <>
            <dt className="text-dim">{t("Quelle")}</dt>
            <dd className="truncate font-mono text-xs" title={mod.archiveName}>
              {mod.archiveName}
            </dd>
          </>
        )}
        {mod.nexus && (
          <>
            <dt className="text-dim">{t("Nexus-ID")}</dt>
            <dd className="font-mono text-xs">
              {mod.nexus.modId}
              {mod.nexus.fileId && <span className="text-dim"> / {t("Datei {id}", { id: mod.nexus.fileId })}</span>}
            </dd>
          </>
        )}
      </dl>

      {selectedOptions.length > 0 && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">{t("Gewählte Optionen")}</h3>
          <ul className="space-y-1.5 text-[13px]">
            {selectedOptions.map((o, i) => (
              <li key={i} className="flex gap-2">
                <span className="text-dim">{t(o.group)}:</span>
                <span>{o.names.length ? o.names.join(", ") : <em className="text-dim">{t("keine")}</em>}</span>
              </li>
            ))}
          </ul>
        </div>
      )}

      {pairs.length > 0 && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">{t("Konflikte")}</h3>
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
                    {wins ? t("Überschreibt") : t("Überschrieben von")}{" "}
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
        <h3 className="label-caps mb-2 text-xs text-dim">{t("Notizen")}</h3>
        <textarea
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={async () => {
            if (notes === mod.notes) return;
            const s = await run(() => api.updateMod(mod.id, { notes }));
            if (s) setState(s);
          }}
          rows={3}
          placeholder={t("Eigene Notizen zu dieser Mod …")}
          className="w-full resize-y rounded-md border border-line-strong bg-bg px-3 py-2 text-[13px] placeholder:text-dim focus:border-accent focus:outline-none"
        />
      </div>

      <div className="flex flex-wrap items-center gap-2 border-t border-line pt-4">
        <Button size="sm" icon={<RefreshCcw size={14} />} onClick={reinstall}>
          {t("Neue Version einspielen")}
        </Button>
        {mod.archiveName && (
          <Button size="sm" icon={<ArchiveRestore size={14} />} onClick={reinstallFromDownload}>
            {t("Aus Download neu installieren")}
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
      title={t("Mod bearbeiten")}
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
        <Field label={t("Name")}>
          <Input value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label={t("Version")}>
            <Input value={version} onChange={(e) => setVersion(e.target.value)} />
          </Field>
          <Field label={t("Kategorie")}>
            <Input value={category} onChange={(e) => setCategory(e.target.value)} placeholder={t("z. B. Waffen")} />
          </Field>
        </div>
        <Field label={t("Nexus-Mod-ID")} hint={t("Die Zahl aus der Nexus-Adresse (…/mods/1234). Damit kann S2MM nach Updates suchen.")}>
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
  if (!details) return <p className="px-5 py-4 text-sm text-muted">{t("Lade …")}</p>;
  const excludedCount = details.files.filter((file) => file.excluded).length;
  const kinds = [...new Set(details.files.map((file) => file.kind))];
  const setExcludedMany = async (logicals: string[], excluded: boolean) => {
    for (const logical of logicals) {
      if (excluded) excludedRef.current.add(logical);
      else excludedRef.current.delete(logical);
    }
    const state = await run(() => api.updateMod(mod.id, { excludedFiles: [...excludedRef.current] }), {
      success: t("Dateiauswahl gespeichert – zum Übernehmen „Anwenden“ klicken."),
    });
    if (state) setState(state);
    else excludedRef.current = new Set(mod.excludedFiles ?? []);
  };
  const setExcluded = (logical: string, excluded: boolean) => setExcludedMany([logical], excluded);
  const resetExclusions = async () => {
    excludedRef.current.clear();
    const state = await run(() => api.updateMod(mod.id, { excludedFiles: [] }), {
      success: t("Ausschlüsse zurückgesetzt – zum Übernehmen „Anwenden“ klicken."),
    });
    if (state) setState(state);
    else excludedRef.current = new Set(mod.excludedFiles ?? []);
  };
  const setInjection = async (logical: string, original: string, name: string) => {
    if (name) {
      const ok = await confirmDialog(
        t(
          "„{file}“ als „{name}“ einbinden? Das funktioniert nur, wenn die DLL als Proxy für genau diesen Namen gebaut wurde. S2MM kann das nicht prüfen.",
          {
            file: original,
            name,
          },
        ),
        t("Trotzdem umbenennen"),
      );
      if (!ok) return;
    }
    const next = { ...(mod.dllTargets ?? {}) };
    if (name) next[logical] = name;
    else delete next[logical];
    const state = await run(() => api.updateMod(mod.id, { dllTargets: next }), {
      success: t("DLL-Ziel gespeichert – zum Übernehmen „Anwenden“ klicken."),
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
      { success: t("Zielpfad gespeichert – zum Übernehmen „Anwenden“ klicken.") },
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
      toast("error", t("Wähle einen Ordner innerhalb des Spielordners."));
      return;
    }
    const relative = dirCmp === rootCmp ? "" : dir.slice(root.length + 1);
    if (!relative) {
      toast("error", t("Wähle einen Ordner innerhalb des Spielordners."));
      return;
    }
    // The picker chooses the parent folder; append the logical folder or file
    // name so the selected item itself ends up inside it.
    const name = targetEditor.logical.replace(/\\/g, "/").split("/").filter(Boolean).pop() ?? targetEditor.logical;
    setTargetEditor({ ...targetEditor, target: `${relative}/${name}` });
  };
  return (
    <div className="space-y-5 px-5 py-4">
      <p className="text-xs text-dim">{t("Größe im Mod-Speicher: {size}", { size: formatBytes(details.size) })}</p>
      <div>
        <div className="mb-2 flex flex-wrap items-center gap-2">
          <h3 className="label-caps text-xs text-dim">
            {t("Dateien")} ({details.files.length})
          </h3>
          {kinds.map((kind) => (
            <Badge key={kind}>{t(kindLabel[kind].label)}</Badge>
          ))}
          {excludedCount > 0 && (
            <>
              <Badge tone="danger">{t("{n} ausgeschlossen", { n: excludedCount })}</Badge>
              <Button size="sm" variant="ghost" className="ml-auto" onClick={resetExclusions}>
                {t("Ausschlüsse zurücksetzen")}
              </Button>
            </>
          )}
        </div>
        <p
          className="mb-2 text-xs leading-relaxed text-muted"
          title={t("Abgewählte Dateien werden nicht ins Spiel übernommen. Die Mod-Dateien bleiben in der Bibliothek.")}
        >
          {t("Abgewählte Dateien werden nicht ins Spiel übernommen.")}
        </p>
        <div className="rounded-lg border border-line bg-bg p-1.5">
          <ModFileTree
            files={details.files}
            onToggleFile={setExcluded}
            onToggleFiles={setExcludedMany}
            renderFileExtra={(f) =>
              f.rootDll && !f.excluded ? (
                <div className="flex flex-wrap items-center gap-2">
                  <span className="shrink-0 text-[11px] text-muted">{t("Einbinden als")}</span>
                  <select
                    value={f.injectionName ?? ""}
                    onChange={(e) => setInjection(f.logical, f.logical.split("/").pop() ?? f.logical, e.target.value)}
                    aria-label={t("DLL-Injektionsname")}
                    title={t("Nur ändern, wenn die DLL als Proxy für diesen Namen gebaut wurde.")}
                    className="h-7 max-w-[220px] rounded-md border border-line-strong bg-bg pl-2 pr-7 font-mono text-[11px] text-text focus:border-accent focus:outline-none"
                  >
                    <option value="">{t("Original ({name})", { name: f.logical.split("/").pop() ?? f.logical })}</option>
                    {f.injectionOptions.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </select>
                  {f.injectionName && <Badge tone="accent">{t("Umbenannt")}</Badge>}
                </div>
              ) : null
            }
          />
        </div>
      </div>
      {(details.unmapped.length > 0 || details.unmappedDirs.length > 0) && (
        <div>
          <h3 className="label-caps mb-2 text-xs text-dim">
            {t("Nicht installiert ({n})", { n: details.unmapped.length + details.unmappedDirs.length })}
          </h3>
          <p className="mb-2 text-xs leading-relaxed text-muted">
            {t(
              "Dokumentation, Bilder oder Dateien, deren Ziel S2MM nicht erkennen konnte. Lose .cfg-Dateien funktionieren in Stalker 2 nur in einer .pak.",
            )}
          </p>
          <p className="mb-2 text-xs leading-relaxed text-muted">{t("Markierte Dateien werden an den angegebenen Pfad kopiert.")}</p>
          <p className="mb-2 text-xs leading-relaxed text-dim">
            {t("Ordnerziele gelten auch dann, wenn keine Dateien darin ausgewählt sind.")}
          </p>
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
          title={targetEditor.kind === "dir" ? t("Zielordner ändern") : t("Zielpfad ändern")}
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
              label={targetEditor.kind === "dir" ? t("Zielordner") : t("Zielpfad")}
              hint={
                targetEditor.kind === "dir"
                  ? t("Vollständiger Ordnerpfad im Spiel. Beim Auswählen im Dateimanager wird der Ordnername angehängt.")
                  : t("Relativ zum Spielordner. Standard: Stalker2/<Pfad>.")
              }
            >
              <div className="flex gap-2">
                <Input
                  value={targetEditor.target}
                  onChange={(e) => setTargetEditor({ ...targetEditor, target: e.target.value })}
                  autoFocus
                />
                <Button icon={<FolderOpen size={15} />} onClick={chooseTargetFolder} disabled={!appState?.game?.path}>
                  {t("Ordner wählen")}
                </Button>
              </div>
            </Field>
            {targetEditor.kind === "file" && (
              <p className="text-xs leading-relaxed text-info">{t("Lose .cfg/.ini-Dateien funktionieren oft nur in einer .pak.")}</p>
            )}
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
              {t("Pak-Inhalt")} ({details.paks.length})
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
                  <span className="font-mono text-[11px] text-dim">{p.error ? t("Fehler") : t("{n} Assets", { n: p.assets.length })}</span>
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
      <span className="flex-1 text-muted">{t("Nutzt die Mod das Mod Configuration Menu? Ihre Werte lassen sich hier bearbeiten.")}</span>
      <Button
        size="sm"
        onClick={() => {
          setMcmFilter(mod.name.split(/[\s-]+/)[0]);
          setPage("mcm");
        }}
      >
        {t("MCM-Einstellungen")}
      </Button>
    </div>
  );
  if (!details) return <p className="px-5 py-4 text-sm text-muted">{t("Lade …")}</p>;
  if (details.configFiles.length === 0) {
    return (
      <div className="px-5 py-4">
        {mcmLink}
        <div className="text-[13px] leading-relaxed text-muted">
          <FileCode2 size={28} className="mb-3 text-dim" />
          {t(
            "Diese Mod enthält keine bearbeitbaren Konfigurationsdateien (z. B. .ini, .lua, .json). Pak-Mods werden über ihre Optionen oder durch eine andere Variante angepasst.",
          )}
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
        aria-label={t("Konfigurationsdatei")}
        className="h-9 w-full rounded-md border border-line-strong bg-bg pl-2 pr-8 font-mono text-xs text-text focus:border-accent focus:outline-none"
      >
        <option value="">{t("Datei wählen …")}</option>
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
            aria-label={t("Dateiinhalt")}
            className="mt-3 min-h-80 flex-1 resize-none rounded-md border border-line-strong bg-bg p-3 font-mono text-[12px] leading-5 focus:border-accent focus:outline-none"
          />
          <div className="mt-3 flex items-center gap-2">
            <span className="text-xs text-dim">{dirty ? t("Ungespeicherte Änderungen") : t("Gespeichert")}</span>
            <Button size="sm" variant="ghost" className="ml-auto" disabled={!dirty} onClick={() => setText(original)}>
              {t("Verwerfen")}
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
                  toast("success", s.pending ? t("Gespeichert – zum Übernehmen „Anwenden“ klicken.") : t("Gespeichert."));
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
