import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { DndContext, KeyboardSensor, PointerSensor, closestCenter, useSensor, useSensors, type DragEndEvent } from "@dnd-kit/core";
import { SortableContext, arrayMove, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  AlertTriangle,
  ArrowDownCircle,
  ArrowUpCircle,
  Check,
  FilePlus2,
  FolderPlus,
  GripVertical,
  ListChecks,
  Package,
  RefreshCw,
  Search,
  Settings2,
  Sparkles,
  Trash2,
  Wand2,
} from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { useInstall } from "../App";
import { Badge, Button, Empty, Toggle, confirmDialog, kindLabel, profileName } from "../components/ui";
import type { ModView } from "../types";
import { ModDetail } from "./ModDetail";
import { AutosortDialog } from "./AutosortDialog";
import { t, tp, type MessageKey } from "../i18n";

type Filter = "all" | "enabled" | "disabled" | "updates" | "issues";

const filters: { id: Filter; label: MessageKey }[] = [
  { id: "all", label: "mods.filter.all" },
  { id: "enabled", label: "mods.filter.enabled" },
  { id: "disabled", label: "mods.filter.disabled" },
  { id: "updates", label: "mods.filter.updates" },
  { id: "issues", label: "mods.filter.issues" },
];

export function hasIssue(m: ModView) {
  return m.needsSetup || m.plan.files === 0 || (m.enabled && m.conflicts.loses > 0);
}

export function ModThumb({ mod, size = 36 }: { mod: ModView; size?: number }) {
  const [failed, setFailed] = useState(false);
  if (mod.pictureUrl && !failed) {
    return (
      <img
        src={mod.pictureUrl}
        alt=""
        onError={() => setFailed(true)}
        className="shrink-0 rounded object-cover"
        style={{ width: size, height: size }}
      />
    );
  }
  return (
    <div
      className="flex shrink-0 items-center justify-center rounded bg-raised font-display font-semibold text-dim"
      style={{ width: size, height: size, fontSize: size * 0.42 }}
    >
      {mod.name.slice(0, 1).toUpperCase()}
    </div>
  );
}

export function useToggleMods() {
  const { state, run, setState, toast } = useStore();
  return async (ids: string[], enabled: boolean) => {
    const before = state?.activeProfile;
    const s = await run(() => api.setEnabled(ids, enabled));
    if (!s) return;
    setState(s);
    if (before === "vanilla" && s.activeProfile !== before) {
      const profile = s.profiles.find((p) => p.id === s.activeProfile);
      toast("info", t("mods.toast.profileSwitched", { name: profileName(profile?.id, profile?.name) }));
    }
  };
}

function ModRow({
  mod,
  selected,
  draggable,
  selecting,
  checked,
  onToggle,
}: {
  mod: ModView;
  selected: boolean;
  draggable: boolean;
  selecting: boolean;
  checked: boolean;
  onToggle: (shift: boolean) => void;
}) {
  const { state: appState, setSelectedMod, setOptionsFor } = useStore();
  const steamOnly = appState?.settings.platform === "gog" && /Magazines Rechambered/i.test(mod.name);
  const toggleMods = useToggleMods();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: mod.id,
    disabled: !draggable,
  });
  const style = { transform: CSS.Translate.toString(transform), transition };

  return (
    <div
      ref={setNodeRef}
      style={style}
      onClick={(e) => (selecting ? onToggle(e.shiftKey) : setSelectedMod(mod.id))}
      className={`group flex h-[54px] cursor-default items-center gap-3 border-b border-line px-3 transition-colors ${
        checked && selecting ? "bg-accent-soft" : selected ? "bg-raised" : "hover:bg-hover/50"
      } ${isDragging ? "relative z-10 bg-raised shadow-2xl ring-1 ring-accent/50" : ""} ${mod.enabled ? "" : "text-muted"}`}
    >
      {selecting ? (
        <button
          type="button"
          role="checkbox"
          aria-checked={checked}
          aria-label={t("mods.row.select")}
          onClick={(e) => {
            e.stopPropagation();
            onToggle(e.shiftKey);
          }}
          className={`flex h-5 w-5 shrink-0 items-center justify-center rounded border transition-colors ${
            checked ? "border-accent bg-accent text-accent-ink" : "border-line-strong text-transparent hover:border-accent"
          }`}
        >
          <Check size={14} />
        </button>
      ) : (
        <button
          {...attributes}
          {...listeners}
          aria-label={t("mods.row.move", { name: mod.name })}
          disabled={!draggable}
          className="cursor-grab text-dim hover:text-muted active:cursor-grabbing disabled:cursor-not-allowed disabled:opacity-20"
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical size={16} />
        </button>
      )}
      <span className="w-7 text-right font-mono text-xs text-dim">{String(mod.priority).padStart(2, "0")}</span>
      <Toggle
        checked={mod.enabled}
        label={mod.enabled ? t("common.action.disable") : t("common.action.enable")}
        onChange={(v) => toggleMods([mod.id], v)}
      />
      <ModThumb mod={mod} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className={`truncate font-medium ${mod.enabled ? "text-text" : ""}`}>{mod.name}</span>
          {mod.version && <span className="shrink-0 font-mono text-[11px] text-dim">v{mod.version.replace(/^v/i, "")}</span>}
        </div>
        <div className="truncate text-xs text-dim">
          {mod.author ? t("mods.row.byAuthor", { author: mod.author }) : (mod.archiveName ?? t("mods.row.manual"))}
          {mod.category && <span> · {mod.category}</span>}
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {mod.layout.fomod && (
          <Badge title={mod.layout.groups.length > 0 ? tp("mods.row.fomodGroups", mod.layout.groups.length) : t("mods.row.fomodAuto")}>
            FOMOD
          </Badge>
        )}
        {mod.needsSetup && (
          <button
            onClick={(e) => {
              e.stopPropagation();
              setOptionsFor(mod.id);
            }}
          >
            <Badge tone="accent" title={t("mods.row.needsSetup")}>
              <Settings2 size={11} /> {t("mods.badge.options")}
            </Badge>
          </button>
        )}
        {mod.update?.available && (
          <Badge tone="info" title={t("mods.row.newVersion", { v: mod.update.latestVersion ?? "" })}>
            <Sparkles size={11} /> {t("mods.badge.update")}
          </Badge>
        )}
        {mod.generatedFrom && (
          <Badge tone="info" title={t("mods.row.generatedPatch")}>
            {t("mods.badge.patch")}
          </Badge>
        )}
        {steamOnly && (
          <Badge tone="danger" title={t("mods.row.steamOnly")}>
            <AlertTriangle size={11} /> {t("mods.badge.steamOnly")}
          </Badge>
        )}
        {mod.plan.files === 0 && (
          <Badge tone="danger" title={t("mods.row.noFiles")}>
            <AlertTriangle size={11} /> {t("mods.badge.empty")}
          </Badge>
        )}
        {mod.enabled && mod.plan.fullyOverwritten && (
          <Badge tone="danger" title={t("mods.row.fullyOverwritten")}>
            <AlertTriangle size={11} /> {t("mods.badge.overwritten")}
          </Badge>
        )}
        {mod.enabled && mod.conflicts.wins > 0 && (
          <span className="flex items-center gap-0.5 font-mono text-[11px] text-ok" title={tp("mods.row.wins", mod.conflicts.wins)}>
            <ArrowUpCircle size={13} />
            {mod.conflicts.wins}
          </span>
        )}
        {mod.enabled && mod.conflicts.loses > 0 && (
          <span className="flex items-center gap-0.5 font-mono text-[11px] text-danger" title={tp("mods.row.loses", mod.conflicts.loses)}>
            <ArrowDownCircle size={13} />
            {mod.conflicts.loses}
          </span>
        )}
        {mod.plan.kinds.map((k) => (
          <Badge key={k} title={t(kindLabel[k].title)}>
            {t(kindLabel[k].label)}
          </Badge>
        ))}
      </div>
    </div>
  );
}

export function ModsPage() {
  const { state, run, setState, selectedMod, setSelectedMod, toast, setPage } = useStore();
  const install = useInstall();
  const toggleMods = useToggleMods();
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sorting, setSorting] = useState(false);
  const [selecting, setSelecting] = useState(false);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [lastChecked, setLastChecked] = useState<string | null>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  useEffect(() => {
    if (!selecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSelecting(false);
        setChecked(new Set());
        setLastChecked(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selecting]);

  const mods = state?.mods ?? [];
  const s2mmMod = mods.find((m) => m.enabled && m.name.startsWith("S2MM (Stalker 2 Mod Menu)"));
  const mcmMod = mods.find((m) => m.enabled && m.name === "Mod Configuration Menu");
  const duplicatePair = useMemo(() => {
    const norm = (name: string) => name.toLowerCase().replace(/[^a-z0-9]/g, "");
    const enabled = mods.filter((m) => m.enabled && !m.generatedFrom);
    for (let i = 0; i < enabled.length; i++) {
      for (let j = i + 1; j < enabled.length; j++) {
        const a = norm(enabled[i].name);
        const b = norm(enabled[j].name);
        if (a === b) return [enabled[i], enabled[j]] as const;
        if (a.replace(/p$/, "") === b.replace(/p$/, "") && (/(_| )p$/i.test(enabled[i].name) || /(_| )p$/i.test(enabled[j].name))) {
          return [enabled[i], enabled[j]] as const;
        }
      }
    }
    return null;
  }, [mods]);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return mods.filter((m) => {
      if (q && !`${m.name} ${m.author ?? ""} ${m.category ?? ""}`.toLowerCase().includes(q)) return false;
      switch (filter) {
        case "enabled":
          return m.enabled;
        case "disabled":
          return !m.enabled;
        case "updates":
          return !!m.update?.available;
        case "issues":
          return hasIssue(m);
        default:
          return true;
      }
    });
  }, [mods, query, filter]);

  if (!state) return null;
  const draggable = !query && filter === "all" && !selecting;
  const selected = mods.find((m) => m.id === selectedMod) ?? null;
  const updates = mods.filter((m) => m.update?.available).length;
  const active = mods.filter((m) => m.enabled).length;
  const defaultProfile = state.profiles.find((p) => p.id !== "vanilla");
  const dllConflictFiles = [...new Set(state.dllConflicts.map((c) => c.file.split("/").pop() ?? c.file))];

  const clearSelection = () => {
    setChecked(new Set());
    setLastChecked(null);
  };

  const exitSelecting = () => {
    setSelecting(false);
    clearSelection();
  };

  const toggleChecked = (id: string, shift: boolean) => {
    const ids = visible.map((m) => m.id);
    setChecked((previous) => {
      const next = new Set(previous);
      if (shift && lastChecked) {
        const from = ids.indexOf(lastChecked);
        const to = ids.indexOf(id);
        if (from >= 0 && to >= 0) {
          const [lo, hi] = from < to ? [from, to] : [to, from];
          for (let i = lo; i <= hi; i++) next.add(ids[i]);
          return next;
        }
      }
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
    setLastChecked(id);
  };

  const selectAllVisible = () => {
    setChecked(new Set(visible.map((m) => m.id)));
    setLastChecked(null);
  };

  const bulkToggle = async (enabled: boolean) => {
    const ids = [...checked];
    if (ids.length) await toggleMods(ids, enabled);
  };

  const removeChecked = async () => {
    const ids = [...checked];
    if (!ids.length) return;
    const ok = await confirmDialog(tp("mods.confirm.removeSelected", ids.length), t("common.action.remove"));
    if (!ok) return;
    const next = await run(() => api.removeMods(ids), {
      busy: t("mods.busy.removing"),
      success: tp("mods.toast.removed", ids.length),
    });
    if (next) {
      setState(next);
      setSelectedMod(null);
      exitSelecting();
    }
  };

  const onDragEnd = async (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const ids = mods.map((m) => m.id);
    const next = arrayMove(ids, ids.indexOf(String(e.active.id)), ids.indexOf(String(e.over.id)));
    setState({ ...state, mods: next.map((id, i) => ({ ...mods.find((m) => m.id === id)!, priority: i + 1 })) });
    const s = await run(() => api.reorderMods(next));
    if (s) setState(s);
  };

  const addFiles = async () => {
    const files = await open({
      multiple: true,
      title: t("mods.action.addMany"),
      filters: [{ name: t("mods.fileFilter"), extensions: ["zip", "7z", "rar", "pak", "utoc", "ucas", "dll", "asi"] }],
    });
    if (files) install(Array.isArray(files) ? files : [files]);
  };

  const addFolder = async () => {
    const dir = await open({ directory: true, title: t("mods.action.addModFolder") });
    if (typeof dir === "string") install([dir]);
  };

  return (
    <div className="flex h-full">
      <section className="flex min-w-0 flex-1 flex-col">
        <div className="flex flex-wrap items-center gap-2 px-5 pb-3 pt-4">
          <Button variant="primary" icon={<FilePlus2 size={16} />} onClick={addFiles}>
            {t("mods.action.add")}
          </Button>
          <Button icon={<FolderPlus size={16} />} onClick={addFolder}>
            {t("common.label.folder")}
          </Button>
          {state.nexusEnabled && state.settings.nexusApiKey && (
            <Button
              icon={<RefreshCw size={15} />}
              onClick={async () => {
                const s = await run(() => api.checkUpdates(), { busy: t("mods.busy.checkingUpdates") });
                if (s) {
                  setState(s);
                  const n = s.mods.filter((m) => m.update?.available).length;
                  toast(n ? "info" : "success", n ? tp("mods.toast.updatesAvailable", n) : t("mods.toast.allUpToDate"));
                }
              }}
            >
              {t("mods.action.checkUpdates")}
            </Button>
          )}
          <Button icon={<Wand2 size={15} />} onClick={() => setSorting(true)} disabled={mods.length < 2}>
            {t("autosort.title")}
          </Button>
          <Button
            icon={<ListChecks size={15} />}
            variant={selecting ? "primary" : "secondary"}
            disabled={!selecting && mods.length === 0}
            onClick={() => {
              if (selecting) {
                exitSelecting();
              } else {
                setSelecting(true);
                clearSelection();
                setSelectedMod(null);
              }
            }}
          >
            {selecting ? t("common.action.done") : t("common.action.select")}
          </Button>
          <div className="relative ml-auto w-64">
            <Search size={15} className="pointer-events-none absolute left-3 top-2.5 text-dim" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("mods.search.placeholder")}
              aria-label={t("mods.search.placeholder")}
              className="h-9 w-full rounded-md border border-line-strong bg-bg pl-9 pr-3 text-sm placeholder:text-dim focus:border-accent focus:outline-none"
            />
          </div>
        </div>

        <div className="flex items-center gap-1 px-5 pb-3">
          {filters
            .filter((f) => f.id !== "updates" || state.nexusEnabled)
            .map((f) => (
              <button
                key={f.id}
                onClick={() => setFilter(f.id)}
                className={`h-7 rounded-full px-3 text-xs transition-colors ${
                  filter === f.id ? "bg-accent text-accent-ink font-semibold" : "text-muted hover:bg-hover hover:text-text"
                }`}
              >
                {t(f.label)}
                {f.id === "updates" && updates > 0 && <span className="ml-1 font-mono">{updates}</span>}
              </button>
            ))}
          <span className="ml-auto text-xs text-dim">
            {t("mods.summary.active", { n: active, total: mods.length })}
            {!draggable && mods.length > 0 && !selecting && " · " + t("mods.sort.filterHint")}
          </span>
        </div>

        {selecting && (
          <div className="mx-5 mb-3 flex flex-wrap items-center gap-2 rounded-md border border-line bg-panel px-3 py-2 text-xs">
            <span className="font-medium">{t("mods.selection.count", { n: checked.size })}</span>
            <Button size="sm" variant="ghost" onClick={selectAllVisible}>
              {t("mods.selection.selectAll")}
            </Button>
            <Button size="sm" variant="ghost" disabled={!checked.size} onClick={clearSelection}>
              {t("mods.selection.clear")}
            </Button>
            <div className="ml-auto flex flex-wrap items-center gap-2">
              <Button size="sm" disabled={!checked.size} onClick={() => bulkToggle(true)}>
                {t("mods.selection.enable")}
              </Button>
              <Button size="sm" disabled={!checked.size} onClick={() => bulkToggle(false)}>
                {t("mods.selection.disable")}
              </Button>
              <Button size="sm" variant="danger" icon={<Trash2 size={14} />} disabled={!checked.size} onClick={removeChecked}>
                {t("mods.selection.remove")}
              </Button>
              <Button size="sm" variant="ghost" onClick={exitSelecting}>
                {t("common.action.done")}
              </Button>
            </div>
          </div>
        )}

        {state.activeProfile === "vanilla" && (
          <Banner
            tone="info"
            action={
              <Button
                size="sm"
                onClick={async () => {
                  if (!defaultProfile) return;
                  const s = await run(() => api.switchProfile(defaultProfile.id));
                  if (s) setState(s);
                }}
              >
                {t("mods.action.switchProfile", { name: profileName(defaultProfile?.id, defaultProfile?.name) })}
              </Button>
            }
          >
            {t("mods.banner.vanilla")}
          </Banner>
        )}
        {state.asiPlugins > 0 && !state.asiLoader && (
          <Banner
            tone="danger"
            action={
              <Button size="sm" onClick={() => run(() => api.openUrl("https://github.com/ThirteenAG/Ultimate-ASI-Loader/releases"))}>
                {t("mods.action.getAsiLoader")}
              </Button>
            }
          >
            {t("mods.banner.asiLoader")}
          </Banner>
        )}
        {state.gameUpdated && <Banner tone="info">{t("mods.banner.gameUpdated")}</Banner>}
        {s2mmMod && mcmMod && (
          <Banner
            tone="accent"
            action={
              <Button size="sm" onClick={() => toggleMods([mcmMod.id], false)}>
                {t("mods.action.disableMcm")}
              </Button>
            }
          >
            {t("mods.banner.mcm")}
          </Banner>
        )}
        {duplicatePair && (
          <Banner
            tone="accent"
            action={
              <Button
                size="sm"
                onClick={async () => {
                  const generated = /(_| )p$/i.test(duplicatePair[0].name) ? duplicatePair[0] : duplicatePair[1];
                  const base = generated.id === duplicatePair[0].id ? duplicatePair[1] : duplicatePair[0];
                  const s = await run(() => api.attachGenerated(generated.id, base.id), { busy: t("mods.busy.linkingPatch") });
                  if (s) {
                    setState(s);
                    toast("success", t("mods.toast.linkedPatch", { name: generated.name }));
                  }
                }}
              >
                {t("mods.action.linkPatch")}
              </Button>
            }
          >
            {t("mods.banner.duplicate", { a: duplicatePair[0].name, b: duplicatePair[1].name })}
          </Banner>
        )}
        {state.unmanaged.length > 0 && (
          <Banner
            tone="accent"
            action={
              <div className="flex gap-2">
                <Button
                  size="sm"
                  onClick={async () => {
                    const r = await run(() => api.overwriteImport(state.unmanaged), { busy: t("mods.busy.adopting") });
                    if (r) {
                      setState(r);
                      toast("success", t("mods.toast.movedToOverwrite"));
                    }
                  }}
                >
                  {t("mods.action.inOverwrite")}
                </Button>
                <Button
                  size="sm"
                  onClick={async () => {
                    const r = await run(() => api.importUnmanaged(state.unmanaged), { busy: t("mods.busy.adopting") });
                    if (r) {
                      setState(r.state);
                      r.errors.forEach((e) => toast("error", e));
                      if (r.added.length) toast("success", tp("mods.toast.adopted", r.added.length));
                    }
                  }}
                >
                  {t("mods.action.adopt")}
                </Button>
              </div>
            }
          >
            {tp("mods.banner.unmanaged", state.unmanaged.length)}
          </Banner>
        )}
        {state.conflictErrors > 0 && (
          <Banner
            tone="accent"
            action={
              <Button size="sm" onClick={() => setPage("conflicts")}>
                {t("mods.action.details")}
              </Button>
            }
          >
            {tp("mods.banner.conflictErrors", state.conflictErrors)}
          </Banner>
        )}
        {state.dllConflicts.length > 0 && (
          <Banner
            tone="danger"
            action={
              <Button size="sm" variant="danger" onClick={() => setPage("conflicts")}>
                {t("mods.action.checkConflicts")}
              </Button>
            }
          >
            {t("mods.banner.dllConflict", {
              files: dllConflictFiles.join(", "),
            })}
          </Banner>
        )}

        <div className="min-h-0 flex-1 overflow-y-auto border-t border-line">
          {mods.length === 0 ? (
            <Empty icon={<Package size={44} />} title={t("mods.empty.title")}>
              {state.nexusEnabled ? t("mods.empty.bodyNexus") : t("mods.empty.body")}
            </Empty>
          ) : visible.length === 0 ? (
            <Empty icon={<Search size={40} />} title={t("mods.empty.noResults")} />
          ) : (
            <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
              <SortableContext items={visible.map((m) => m.id)} strategy={verticalListSortingStrategy}>
                {visible.map((m) => (
                  <ModRow
                    key={m.id}
                    mod={m}
                    selected={m.id === selectedMod}
                    draggable={draggable}
                    selecting={selecting}
                    checked={checked.has(m.id)}
                    onToggle={(shift) => toggleChecked(m.id, shift)}
                  />
                ))}
              </SortableContext>
            </DndContext>
          )}
          {mods.length > 1 && <p className="px-5 py-4 text-xs leading-relaxed text-dim">{t("mods.sort.hint")}</p>}
        </div>
      </section>
      {selected && <ModDetail key={selected.id} mod={selected} />}
      {sorting && <AutosortDialog onClose={() => setSorting(false)} />}
    </div>
  );
}

export function Banner({
  tone,
  children,
  action,
}: {
  tone: "accent" | "info" | "danger";
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  const cls = {
    accent: "border-accent/30 bg-accent-soft",
    info: "border-info/30 bg-info-soft",
    danger: "border-danger/30 bg-danger-soft",
  }[tone];
  return (
    <div className={`mx-5 mb-3 flex items-center gap-3 rounded-md border px-3.5 py-2.5 text-[13px] leading-snug ${cls}`}>
      <AlertTriangle size={16} className={tone === "info" ? "text-info" : tone === "danger" ? "text-danger" : "text-accent"} />
      <p className="flex-1">{children}</p>
      {action}
    </div>
  );
}
