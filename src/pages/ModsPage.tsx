import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type RefObject } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { DndContext, KeyboardSensor, PointerSensor, closestCenter, useSensor, useSensors, type DragEndEvent } from "@dnd-kit/core";
import { SortableContext, arrayMove, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  AlertTriangle,
  ArchiveRestore,
  ArrowDownCircle,
  ArrowRight,
  ArrowUpCircle,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronsDown,
  ChevronsUp,
  ChevronUp,
  ExternalLink,
  FileCog,
  FilePlus2,
  FolderInput,
  FolderOpen,
  FolderTree,
  GripVertical,
  Info,
  ListChecks,
  MoreVertical,
  Move,
  Package,
  Palette,
  PanelRight,
  Pencil,
  Plus,
  RefreshCcw,
  RefreshCw,
  Search,
  Settings2,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api, nexusModUrl } from "../api";
import { useStore, type ModTab } from "../store";
import { useInstall } from "../App";
import {
  Badge,
  Button,
  Checkbox,
  ColorModal,
  Empty,
  Field,
  IconButton,
  Input,
  Modal,
  PageHeader,
  Panel,
  PillFilter,
  Toggle,
  kindLabel,
  markerContrastOutline,
  separatorRowBackground,
  separatorRowForeground,
} from "../components/ui";
import { confirmDialog } from "../components/ConfirmDialog";
import { useDropdown, type DropdownItem, type DropdownTriggerProps } from "../components/Dropdown";
import { markerTop, scrollbarMetrics, scrollTopForRowCenter } from "./mod-list-scroll.mjs";
import type { AppState, ListEntry, ModView } from "../types";
import { ModDetail } from "./ModDetail";
import { t, tp, type MessageKey } from "../i18n";

type Filter = "all" | "enabled" | "disabled" | "updates" | "issues";
type SeparatorMode = "filter" | "showAll" | "hide";
type SeparatorEntry = Extract<ListEntry, { kind: "separator" }>;
type ModStatus = "danger" | "info" | "ok";

interface SeparatorSummary {
  mods: number;
  wins: number;
  loses: number;
  updates: number;
  warning: boolean;
  childStatus: ModStatus | null;
}

const MENU_KEY_SEPARATOR_PREFIX = "menu:separator:";
const MENU_KEY_BACKGROUND = "menu:background";
const separatorMenuKey = (id: string) => `${MENU_KEY_SEPARATOR_PREFIX}${id}`;
const separatorIdFromMenuKey = (key: string | null) =>
  key?.startsWith(MENU_KEY_SEPARATOR_PREFIX) ? key.slice(MENU_KEY_SEPARATOR_PREFIX.length) : null;
const modIdFromMenuKey = (key: string | null) =>
  key && key !== MENU_KEY_BACKGROUND && separatorIdFromMenuKey(key) === null ? key : null;

type Row =
  | { kind: "mod"; mod: ModView }
  | { kind: "separator"; separator: SeparatorEntry; count: number };

const filters: { id: Filter; label: MessageKey }[] = [
  { id: "all", label: "mods.filter.all" },
  { id: "enabled", label: "mods.filter.enabled" },
  { id: "disabled", label: "mods.filter.disabled" },
  { id: "updates", label: "mods.filter.updates" },
  { id: "issues", label: "mods.filter.issues" },
];

const separatorModes: { id: SeparatorMode; label: MessageKey }[] = [
  { id: "filter", label: "mods.separator.mode.filter" },
  { id: "showAll", label: "mods.separator.mode.showAll" },
  { id: "hide", label: "mods.separator.mode.hide" },
];

export function hasIssue(m: ModView) {
  return m.needsSetup || m.plan.files === 0 || (m.enabled && m.conflicts.loses > 0);
}

function modStatus(m: ModView): ModStatus | null {
  if (m.conflicts.loses > 0 || hasIssue(m)) return "danger";
  if (m.update?.available) return "info";
  if (m.conflicts.wins > 0) return "ok";
  return null;
}

function statusColor(status: ModStatus | null): string | null {
  switch (status) {
    case "danger":
      return "var(--color-danger)";
    case "info":
      return "var(--color-info)";
    case "ok":
      return "var(--color-ok)";
    default:
      return null;
  }
}

function mostSevereStatus(statuses: ModStatus[]): ModStatus | null {
  if (statuses.includes("danger")) return "danger";
  if (statuses.includes("info")) return "info";
  if (statuses.includes("ok")) return "ok";
  return null;
}

function summarizeGroup(children: ModView[]): SeparatorSummary {
  let wins = 0;
  let loses = 0;
  let updates = 0;
  let warning = false;
  const statuses: ModStatus[] = [];
  for (const child of children) {
    wins += child.conflicts.wins;
    loses += child.conflicts.loses;
    if (child.update?.available) updates += 1;
    if (
      child.needsSetup ||
      child.plan.files === 0 ||
      child.conflicts.loses > 0 ||
      child.update?.available
    ) {
      warning = true;
    }
    const status = modStatus(child);
    if (status) statuses.push(status);
  }
  return {
    mods: children.length,
    wins,
    loses,
    updates,
    warning,
    childStatus: mostSevereStatus(statuses),
  };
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
  const { run, setState } = useStore();
  return async (ids: string[], enabled: boolean) => {
    const s = await run(() => api.setEnabled(ids, enabled));
    if (!s) return;
    setState(s);
  };
}

function ModRow({
  mod,
  selected,
  draggable,
  selecting,
  checked,
  onToggle,
  menuTriggerProps,
  onContextMenu,
}: {
  mod: ModView;
  selected: boolean;
  draggable: boolean;
  selecting: boolean;
  checked: boolean;
  onToggle: (shift: boolean) => void;
  menuTriggerProps: DropdownTriggerProps;
  onContextMenu: (x: number, y: number, trigger: HTMLElement, returnFocus: HTMLElement | null) => void;
}) {
  const { state: appState, setSelectedMod, setOptionsFor } = useStore();
  const steamOnly = appState?.settings.platform === "gog" && /Magazines Rechambered/i.test(mod.name);
  const toggleMods = useToggleMods();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: mod.id,
    disabled: !draggable,
  });
  const style = { transform: CSS.Translate.toString(transform), transition };
  const checkboxShift = useRef(false);
  const contextReturnFocus = useRef<HTMLElement | null>(null);
  const captureContextFocus = () => {
    const active = document.activeElement;
    if (
      active instanceof HTMLElement &&
      active !== document.body &&
      active !== document.documentElement &&
      !active.closest('[role="menu"], [role="listbox"]')
    ) {
      contextReturnFocus.current = active;
    }
  };

  return (
    <div
      ref={setNodeRef}
      style={style}
      data-mod-id={mod.id}
      data-entry-id={mod.id}
      tabIndex={-1}
      onPointerDown={(e) => {
        if (e.button === 2) captureContextFocus();
      }}
      onMouseDown={(e) => {
        if (e.button === 2) captureContextFocus();
      }}
      onClick={(e) => (selecting ? onToggle(e.shiftKey) : setSelectedMod(mod.id))}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        const returnFocus = contextReturnFocus.current;
        contextReturnFocus.current = null;
        onContextMenu(e.clientX, e.clientY, e.currentTarget, returnFocus);
      }}
      className={`group flex h-[54px] cursor-default items-center gap-3 border-b border-l-2 border-line px-3 transition-colors ${
        selected ? "border-l-accent" : "border-l-transparent"
      } ${
        checked && selecting ? "bg-accent-soft" : selected ? "bg-raised" : "hover:bg-hover/50"
      } ${isDragging ? "relative z-10 bg-raised shadow-2xl ring-1 ring-accent/50" : ""} ${mod.enabled ? "" : "text-muted"}`}
    >
      {selecting ? (
        // Checkbox stops propagation and its onChange does not expose the event;
        // capture Shift on the wrapper to keep shift-range selection working.
        <span
          className="flex shrink-0"
          onClickCapture={(e) => {
            checkboxShift.current = e.shiftKey;
          }}
        >
          <Checkbox checked={checked} onChange={() => onToggle(checkboxShift.current)} label={t("mods.row.select")} />
        </span>
      ) : (
        <IconButton
          {...attributes}
          {...listeners}
          label={t("mods.row.move", { name: mod.name })}
          disabled={!draggable}
          className="cursor-grab active:cursor-grabbing disabled:cursor-not-allowed"
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical size={16} />
        </IconButton>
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
          {mod.version && <span className="shrink-0 font-mono text-xs text-dim">v{mod.version.replace(/^v/i, "")}</span>}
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
          <Button
            size="sm"
            variant="ghost"
            onClick={(e) => {
              e.stopPropagation();
              setOptionsFor(mod.id);
            }}
          >
            <Badge tone="accent" title={t("mods.row.needsSetup")}>
              <Settings2 size={11} /> {t("mods.badge.options")}
            </Badge>
          </Button>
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
          <span className="flex items-center gap-0.5 font-mono text-xs text-ok" title={tp("mods.row.wins", mod.conflicts.wins)}>
            <ArrowUpCircle size={13} />
            {mod.conflicts.wins}
          </span>
        )}
        {mod.enabled && mod.conflicts.loses > 0 && (
          <span className="flex items-center gap-0.5 font-mono text-xs text-danger" title={tp("mods.row.loses", mod.conflicts.loses)}>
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
      <IconButton
        {...menuTriggerProps}
        type="button"
        label={t("mods.row.menu", { name: mod.name })}
        onClick={(e) => {
          e.stopPropagation();
          menuTriggerProps.onClick(e);
        }}
        className="-mr-1 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
      >
        <MoreVertical size={15} />
      </IconButton>
    </div>
  );
}

function SeparatorRow({
  separator,
  count,
  expanded,
  collapsible,
  filtering,
  selected,
  checked,
  selecting,
  draggable,
  summary,
  onToggleCollapse,
  onToggleCheck,
  onSelect,
  menuTriggerProps,
  onContextMenu,
}: {
  separator: SeparatorEntry;
  count: number;
  expanded: boolean;
  collapsible: boolean;
  filtering: boolean;
  selected: boolean;
  checked: boolean;
  selecting: boolean;
  draggable: boolean;
  summary: SeparatorSummary | null;
  onToggleCollapse: () => void;
  onToggleCheck: (shift: boolean) => void;
  onSelect: () => void;
  menuTriggerProps: DropdownTriggerProps;
  onContextMenu: (x: number, y: number, trigger: HTMLElement, returnFocus: HTMLElement | null) => void;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: separator.id,
    disabled: !draggable,
  });
  const checkboxShift = useRef(false);
  const contextReturnFocus = useRef<HTMLElement | null>(null);
  const captureContextFocus = () => {
    const active = document.activeElement;
    if (
      active instanceof HTMLElement &&
      active !== document.body &&
      active !== document.documentElement &&
      !active.closest('[role="menu"], [role="listbox"]')
    ) {
      contextReturnFocus.current = active;
    }
  };
  const rowForeground = separator.color ? separatorRowForeground(separator.color) : undefined;
  const rowBackground = separator.color ? separatorRowBackground(separator.color) : null;
  const style: CSSProperties = {
    transform: CSS.Translate.toString(transform),
    transition,
    ...(separator.color && rowBackground && rowForeground
      ? { backgroundColor: rowBackground, color: rowForeground }
      : {}),
  };

  return (
    <div
      ref={setNodeRef}
      style={style}
      data-separator-id={separator.id}
      data-entry-id={separator.id}
      tabIndex={-1}
      onPointerDown={(e) => {
        if (e.button === 2) captureContextFocus();
      }}
      onMouseDown={(e) => {
        if (e.button === 2) captureContextFocus();
      }}
      onClick={(e) => (selecting ? onToggleCheck(e.shiftKey) : onSelect())}
      onDoubleClick={(e) => {
        e.stopPropagation();
        if (!selecting && collapsible && !filtering) onToggleCollapse();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        const returnFocus = contextReturnFocus.current;
        contextReturnFocus.current = null;
        onContextMenu(e.clientX, e.clientY, e.currentTarget, returnFocus);
      }}
      className={`group flex h-10 cursor-default items-center gap-3 border-b border-l-2 border-line px-3 text-sm transition-colors ${
        selected
          ? "border-l-accent ring-1 ring-inset ring-accent/60"
          : "border-l-transparent hover:border-l-accent hover:ring-1 hover:ring-inset hover:ring-accent/40"
      } ${
        checked && selecting ? "bg-accent-soft" : selected ? "bg-raised" : "hover:bg-hover/50"
      } ${isDragging ? "relative z-10 shadow-2xl ring-1 ring-accent/50" : ""}`}
    >
      {selecting ? (
        <span
          className="flex shrink-0"
          onClickCapture={(e) => {
            checkboxShift.current = e.shiftKey;
          }}
        >
          <Checkbox
            checked={checked}
            onChange={() => onToggleCheck(checkboxShift.current)}
            label={t("mods.separator.select", { name: separator.name })}
            contrastColor={rowForeground}
          />
        </span>
      ) : (
        <IconButton
          {...attributes}
          {...listeners}
          label={t("mods.separator.move", { name: separator.name })}
          tone={separator.color ? "current" : "muted"}
          disabled={!draggable}
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          className="cursor-grab active:cursor-grabbing disabled:cursor-not-allowed"
        >
          <GripVertical size={16} />
        </IconButton>
      )}
      <span className="w-7 text-right font-mono text-xs">{String(separator.priority).padStart(2, "0")}</span>
      {collapsible && (
        <IconButton
          label={expanded ? t("mods.separator.collapse", { name: separator.name }) : t("mods.separator.expand", { name: separator.name })}
          tone={separator.color ? "current" : "muted"}
          aria-expanded={expanded}
          disabled={filtering}
          onClick={(e) => {
            e.stopPropagation();
            if (!filtering) onToggleCollapse();
          }}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          {expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
        </IconButton>
      )}
      <span className="min-w-0 flex-1 truncate font-semibold" title={separator.name}>
        {separator.name}
      </span>
      <span className="shrink-0 font-mono text-xs" title={tp("mods.separator.mods", count)}>
        {tp("mods.separator.mods", count)}
      </span>
      {summary && (
        <span className="flex shrink-0 items-center gap-1.5">
          {summary.wins > 0 && (
            <Badge
              tone="ok"
              contrast={Boolean(separator.color)}
              title={t("mods.separator.summary.wins", { count: summary.wins })}
            >
              <ArrowUpCircle size={11} />
              {summary.wins}
            </Badge>
          )}
          {summary.loses > 0 && (
            <Badge
              tone="danger"
              contrast={Boolean(separator.color)}
              title={t("mods.separator.summary.loses", { count: summary.loses })}
            >
              <ArrowDownCircle size={11} />
              {summary.loses}
            </Badge>
          )}
          {summary.updates > 0 && (
            <Badge
              tone="info"
              contrast={Boolean(separator.color)}
              title={t("mods.separator.summary.updates", { count: summary.updates })}
            >
              <Sparkles size={11} />
              {summary.updates}
            </Badge>
          )}
          {summary.warning && (
            <Badge
              tone="danger"
              contrast={Boolean(separator.color)}
              title={t("mods.separator.summary.warning")}
            >
              <AlertTriangle size={11} />
            </Badge>
          )}
        </span>
      )}
      <IconButton
        {...menuTriggerProps}
        type="button"
        label={t("mods.separator.menu", { name: separator.name })}
        tone={separator.color ? "current" : "muted"}
        onClick={(e) => {
          e.stopPropagation();
          menuTriggerProps.onClick(e);
        }}
        onDoubleClick={(e) => e.stopPropagation()}
        className="-mr-1 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
      >
        <MoreVertical size={15} />
      </IconButton>
    </div>
  );
}

function NameDialog({
  title,
  initial,
  submitLabel,
  onCancel,
  onSubmit,
}: {
  title: string;
  initial: string;
  submitLabel: string;
  onCancel: () => void;
  onSubmit: (name: string) => void | Promise<void>;
}) {
  const [name, setName] = useState(initial);
  const trimmed = name.trim();
  return (
    <Modal
      title={title}
      onClose={onCancel}
      width="max-w-md"
      footer={
        <>
          <Button variant="ghost" onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={!trimmed}
            onClick={() => {
              if (trimmed) void onSubmit(trimmed);
            }}
          >
            {submitLabel}
          </Button>
        </>
      }
    >
      <Field label={t("mods.separator.nameLabel")}>
        <Input
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("mods.separator.namePlaceholder")}
          onKeyDown={(e) => {
            if (e.key === "Enter" && trimmed) {
              e.preventDefault();
              void onSubmit(trimmed);
            }
          }}
        />
      </Field>
    </Modal>
  );
}

function PriorityDialog({
  separator,
  max,
  onCancel,
  onSubmit,
}: {
  separator: SeparatorEntry;
  max: number;
  onCancel: () => void;
  onSubmit: (position: number) => void | Promise<void>;
}) {
  const [value, setValue] = useState(String(separator.priority).padStart(2, "0"));
  const trimmed = value.trim();
  const parsed = /^\d+$/.test(trimmed) ? Number(trimmed) : NaN;
  const valid = Number.isInteger(parsed) && parsed >= 1 && parsed <= max;
  const submit = () => {
    if (valid) void onSubmit(parsed);
  };
  return (
    <Modal
      title={t("mods.separator.priorityTitle")}
      onClose={onCancel}
      width="max-w-md"
      footer={
        <>
          <Button variant="ghost" onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="primary" disabled={!valid} onClick={submit}>
            {t("mods.separator.prioritySubmit")}
          </Button>
        </>
      }
    >
      <p className="mb-3 text-sm text-muted">{t("mods.separator.priorityHint", { name: separator.name })}</p>
      <Field label={t("mods.separator.priorityLabel")} hint={t("mods.separator.priorityRange", { max })}>
        <Input
          autoFocus
          value={value}
          inputMode="numeric"
          className="font-mono"
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              submit();
            }
          }}
        />
      </Field>
    </Modal>
  );
}

function SeparatorInfoDialog({
  separator,
  modCount,
  enabledCount,
  onClose,
}: {
  separator: SeparatorEntry;
  modCount: number;
  enabledCount: number;
  onClose: () => void;
}) {
  const rows = [
    { label: t("mods.separator.infoName"), value: separator.name },
    { label: t("mods.separator.infoFolder"), value: `mods/${separator.id}`, mono: true },
    {
      label: t("mods.separator.infoColor"),
      value: (
        <>
          <span
            className="inline-block h-4 w-4 rounded-sm border border-line-strong"
            style={{ backgroundColor: separator.color ?? "transparent" }}
          />
          {separator.color ?? t("mods.separator.infoNoColor")}
        </>
      ),
    },
    {
      label: t("mods.separator.infoMods"),
      value: t("mods.separator.infoModsValue", { total: modCount, enabled: enabledCount }),
    },
  ];
  return (
    <Modal
      title={t("mods.separator.infoTitle")}
      onClose={onClose}
      width="max-w-md"
      footer={
        <Button variant="secondary" onClick={onClose}>
          {t("common.action.close")}
        </Button>
      }
    >
      <div className="flex flex-col">
        {rows.map((row) => (
          <div
            key={row.label}
            className="flex items-center justify-between gap-4 border-b border-line py-2 text-sm last:border-b-0"
          >
            <span className="text-muted">{row.label}</span>
            <span className={`inline-flex items-center gap-2 font-medium text-text ${row.mono ? "font-mono text-xs" : ""}`}>
              {row.value}
            </span>
          </div>
        ))}
      </div>
    </Modal>
  );
}

interface ScrollbarMark {
  id: string;
  label: string;
  color: string;
}

interface ScrollbarMarker extends ScrollbarMark {
  top: number;
  outline: string | null;
}

function ModListScrollbar({
  containerRef,
  rows,
  marks,
}: {
  containerRef: RefObject<HTMLDivElement>;
  rows: Row[];
  marks: ScrollbarMark[];
}) {
  const [overlay, setOverlay] = useState<{
    visible: boolean;
    thumbTop: number;
    thumbHeight: number;
    markers: ScrollbarMarker[];
  }>({ visible: false, thumbTop: 0, thumbHeight: 0, markers: [] });
  const rafRef = useRef<number | null>(null);

  const measure = useCallback(() => {
    const container = containerRef.current;
    if (!container) return;
    const clientHeight = container.clientHeight;
    const scrollHeight = container.scrollHeight;
    const trackHeight = Math.max(0, clientHeight - 16);
    const metrics = scrollbarMetrics({
      scrollTop: container.scrollTop,
      clientHeight,
      scrollHeight,
      trackHeight,
    });
    if (!metrics.visible) {
      setOverlay((previous) =>
        previous.visible || previous.markers.length
          ? { visible: false, thumbTop: 0, thumbHeight: 0, markers: [] }
          : previous,
      );
      return;
    }
    const containerRect = container.getBoundingClientRect();
    const elements = new Map<string, HTMLElement>();
    for (const element of container.querySelectorAll<HTMLElement>("[data-entry-id]")) {
      const id = element.dataset.entryId;
      if (id) elements.set(id, element);
    }
    const markers = marks.flatMap((mark) => {
      const element = elements.get(mark.id);
      if (!element) return [];
      const rect = element.getBoundingClientRect();
      const rowTop = rect.top - containerRect.top + container.scrollTop;
      return [
        {
          ...mark,
          top: markerTop({ rowTop, rowHeight: rect.height, contentHeight: scrollHeight, trackHeight }),
          outline: markerContrastOutline(mark.color),
        },
      ];
    });
    setOverlay((previous) => {
      const sameMarkers =
        previous.markers.length === markers.length &&
        previous.markers.every(
          (marker, index) =>
            marker.id === markers[index].id &&
            marker.top === markers[index].top &&
            marker.color === markers[index].color &&
            marker.label === markers[index].label &&
            marker.outline === markers[index].outline,
        );
      if (
        previous.visible &&
        previous.thumbTop === metrics.thumbTop &&
        previous.thumbHeight === metrics.thumbHeight &&
        sameMarkers
      ) {
        return previous;
      }
      return {
        visible: true,
        thumbTop: metrics.thumbTop,
        thumbHeight: metrics.thumbHeight,
        markers,
      };
    });
  }, [containerRef, marks]);

  const scrollToRow = (id: string) => {
    const container = containerRef.current;
    if (!container) return;
    const element = Array.from(container.querySelectorAll<HTMLElement>("[data-entry-id]")).find(
      (candidate) => candidate.dataset.entryId === id,
    );
    if (!element) return;
    const containerRect = container.getBoundingClientRect();
    const rect = element.getBoundingClientRect();
    const rowTop = rect.top - containerRect.top + container.scrollTop;
    container.scrollTop = scrollTopForRowCenter({
      rowTop,
      rowHeight: rect.height,
      clientHeight: container.clientHeight,
      scrollHeight: container.scrollHeight,
    });
  };

  useLayoutEffect(() => {
    measure();
  }, [measure, rows]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const onScroll = () => {
      if (rafRef.current !== null) return;
      rafRef.current = window.requestAnimationFrame(() => {
        rafRef.current = null;
        measure();
      });
    };
    container.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", measure);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => measure());
    observer?.observe(container);
    return () => {
      container.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", measure);
      observer?.disconnect();
      if (rafRef.current !== null) window.cancelAnimationFrame(rafRef.current);
    };
  }, [containerRef, measure]);

  if (!overlay.visible) return null;
  return (
    <div className="mod-list-scrollbar pointer-events-none absolute inset-y-0 right-2 z-[5] w-3">
      <div className="absolute inset-x-0 bottom-2 top-2 rounded-lg bg-bg/45">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute left-0 w-full rounded-lg bg-line-strong"
          style={{ top: overlay.thumbTop, height: overlay.thumbHeight }}
        />
        {overlay.markers.map((mark) => (
          <IconButton
            key={mark.id}
            label={mark.label}
            onClick={() => scrollToRow(mark.id)}
            className="pointer-events-auto absolute! left-[2px]! h-1! w-[calc(100%-4px)]! rounded-sm! p-0! transition-[filter] hover:brightness-125"
            style={{
              top: mark.top,
              transform: "translateY(-50%)",
              backgroundColor: mark.color,
              boxShadow: mark.outline ? `0 0 0 1px ${mark.outline}` : undefined,
            }}
          />
        ))}
      </div>
    </div>
  );
}

export function ModsPage() {
  const { state, run, setState, refresh, selectedMod, setSelectedMod, toast, setPage, setModTab, setOptionsFor, setEditFor } = useStore();
  const install = useInstall();
  const toggleMods = useToggleMods();
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sepMode, setSepMode] = useState<SeparatorMode>("filter");
  const [selecting, setSelecting] = useState(false);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [lastChecked, setLastChecked] = useState<string | null>(null);
  const modMenu = useDropdown({
    role: "menu",
    size: "sm",
    align: "start",
    getContextTrigger: (trigger) => trigger.closest<HTMLElement>("[data-mod-id]") ?? trigger.closest<HTMLElement>("[data-separator-id]"),
  });
  const [createDialog, setCreateDialog] = useState<{ aboveId: string | null } | null>(null);
  const [renameDialog, setRenameDialog] = useState<SeparatorEntry | null>(null);
  const [colorDialog, setColorDialog] = useState<SeparatorEntry | null>(null);
  const [priorityDialog, setPriorityDialog] = useState<SeparatorEntry | null>(null);
  const [infoDialog, setInfoDialog] = useState<SeparatorEntry | null>(null);
  const [sendDialog, setSendDialog] = useState<{
    ids: string[];
    excludeSeparatorId?: string;
    separatorName?: string;
  } | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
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

  useEffect(() => {
    if (!selecting || !modMenu.openKey) return;
    const entryId = modIdFromMenuKey(modMenu.openKey) ?? separatorIdFromMenuKey(modMenu.openKey);
    if (!entryId) return;
    setChecked((previous) => {
      if (previous.has(entryId)) return previous;
      const next = new Set(previous);
      next.add(entryId);
      return next;
    });
  }, [selecting, modMenu.openKey]);

  const mods = state?.mods ?? [];
  const entries = state?.entries ?? [];
  const collapsible = state?.settings.collapsibleSeparators ?? true;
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
  const filtering = query.trim().length > 0 || filter !== "all";

  const matchingModIds = useMemo(() => {
    const q = query.trim().toLowerCase();
    const ids = new Set<string>();
    for (const m of mods) {
      if (q && !`${m.name} ${m.author ?? ""} ${m.category ?? ""}`.toLowerCase().includes(q)) continue;
      let ok = true;
      switch (filter) {
        case "enabled":
          ok = m.enabled;
          break;
        case "disabled":
          ok = !m.enabled;
          break;
        case "updates":
          ok = !!m.update?.available;
          break;
        case "issues":
          ok = hasIssue(m);
          break;
        default:
          ok = true;
      }
      if (ok) ids.add(m.id);
    }
    return ids;
  }, [mods, query, filter]);

  const modById = useMemo(() => new Map(mods.map((m) => [m.id, m])), [mods]);
  const entryById = useMemo(() => new Map(entries.map((entry) => [entry.id, entry])), [entries]);

  useEffect(() => {
    if (selectedMod && !modById.has(selectedMod) && !entryById.has(selectedMod)) {
      setSelectedMod(null);
      setEditFor(null);
    }
  }, [selectedMod, modById, entryById, setSelectedMod, setEditFor]);
  const separatorEntries = useMemo(
    () => entries.filter((entry): entry is SeparatorEntry => entry.kind === "separator"),
    [entries],
  );
  const separatorIds = useMemo(() => new Set(separatorEntries.map((sep) => sep.id)), [separatorEntries]);
  const childrenBySeparator = useMemo(() => {
    const map = new Map<string, ModView[]>();
    let current: string | null = null;
    for (const entry of entries) {
      if (entry.kind === "separator") {
        current = entry.id;
        map.set(current, []);
      } else {
        const mod = modById.get(entry.id);
        if (mod && current) map.get(current)!.push(mod);
      }
    }
    return map;
  }, [entries, modById]);
  const summaryBySeparator = useMemo(() => {
    const map = new Map<string, SeparatorSummary>();
    for (const separator of separatorEntries) {
      map.set(separator.id, summarizeGroup(childrenBySeparator.get(separator.id) ?? []));
    }
    return map;
  }, [separatorEntries, childrenBySeparator]);
  const groups = useMemo(() => {
    const result: { separator: SeparatorEntry | null; mods: ModView[] }[] = [{ separator: null, mods: [] }];
    for (const entry of entries) {
      if (entry.kind === "separator") {
        result.push({ separator: entry, mods: [] });
      } else {
        const mod = modById.get(entry.id);
        if (mod) result[result.length - 1].mods.push(mod);
      }
    }
    return result.filter((group) => group.separator || group.mods.length > 0);
  }, [entries, modById]);
  const rows = useMemo<Row[]>(() => {
    const out: Row[] = [];
    if (!filtering) {
      for (const group of groups) {
        if (group.separator) {
          out.push({ kind: "separator", separator: group.separator, count: group.mods.length });
        }
        if (group.separator && collapsible && group.separator.collapsed) continue;
        for (const mod of group.mods) out.push({ kind: "mod", mod });
      }
      return out;
    }
    if (sepMode === "hide") {
      for (const group of groups) {
        for (const mod of group.mods) {
          if (matchingModIds.has(mod.id)) out.push({ kind: "mod", mod });
        }
      }
      return out;
    }
    const q = query.trim().toLowerCase();
    for (const group of groups) {
      const matching = group.mods.filter((mod) => matchingModIds.has(mod.id));
      if (group.separator) {
        const nameMatches = q.length > 0 && group.separator.name.toLowerCase().includes(q);
        if (sepMode === "showAll" || nameMatches || matching.length > 0) {
          out.push({ kind: "separator", separator: group.separator, count: group.mods.length });
        }
      }
      for (const mod of matching) out.push({ kind: "mod", mod });
    }
    return out;
  }, [groups, filtering, sepMode, collapsible, matchingModIds, query]);
  const visibleEntryIds = useMemo(
    () => rows.map((row) => (row.kind === "mod" ? row.mod.id : row.separator.id)),
    [rows],
  );

  const markDescriptors = useMemo<ScrollbarMark[]>(() => {
    if (!state) return [];
    const settings = state.settings;
    return rows.flatMap((row) => {
      if (row.kind === "mod") {
        if (!settings.modScrollbarMarks) return [];
        const color = statusColor(modStatus(row.mod));
        if (!color) return [];
        return [
          {
            id: row.mod.id,
            label: t("mods.scrollbar.modMark", { name: row.mod.name }),
            color,
          },
        ];
      }
      const separator = row.separator;
      const summary = summaryBySeparator.get(separator.id);
      const color =
        settings.separatorScrollbarColors && separator.color
          ? separator.color
          : separator.collapsed && collapsible && settings.modScrollbarMarks
            ? statusColor(summary?.childStatus ?? null)
            : null;
      if (!color) return [];
      return [
        {
          id: separator.id,
          label: t("mods.scrollbar.separatorMark", { name: separator.name }),
          color,
        },
      ];
    });
  }, [rows, state, collapsible, summaryBySeparator]);

  if (!state) return null;
  const s = state.settings;
  const draggable = !query.trim() && filter === "all" && !selecting;
  const selected = selectedMod ? modById.get(selectedMod) ?? null : null;
  const checkedModIds = [...checked].filter((id) => modById.has(id));
  const updates = mods.filter((m) => m.update?.available).length;
  const active = mods.filter((m) => m.enabled).length;
  const dllConflictFiles = [...new Set(state.dllConflicts.map((c) => c.file.split("/").pop() ?? c.file))];
  const openModId = modIdFromMenuKey(modMenu.openKey);
  const menuMod = openModId ? (mods.find((m) => m.id === openModId) ?? null) : null;
  const openSeparatorId = separatorIdFromMenuKey(modMenu.openKey);
  const menuSeparator = openSeparatorId
    ? (separatorEntries.find((separator) => separator.id === openSeparatorId) ?? null)
    : null;
  const menuIds = menuMod
    ? selecting
      ? checked.has(menuMod.id)
        ? [...checked]
        : [...checked, menuMod.id]
      : [menuMod.id]
    : [];

  const clearSelection = () => {
    setChecked(new Set());
    setLastChecked(null);
  };

  const exitSelecting = () => {
    setSelecting(false);
    clearSelection();
  };

  const toggleChecked = (id: string, shift: boolean) => {
    setChecked((previous) => {
      const next = new Set(previous);
      if (shift && lastChecked) {
        const from = visibleEntryIds.indexOf(lastChecked);
        const to = visibleEntryIds.indexOf(id);
        if (from >= 0 && to >= 0) {
          const [lo, hi] = from < to ? [from, to] : [to, from];
          for (let i = lo; i <= hi; i++) next.add(visibleEntryIds[i]);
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
    setChecked(new Set(visibleEntryIds));
    setLastChecked(null);
  };

  const bulkToggle = async (enabled: boolean) => {
    const ids = [...checked].filter((id) => modById.has(id));
    if (ids.length) await toggleMods(ids, enabled);
  };

  const reorderTo = async (entryIds: string[]) => {
    const next = await run(() => api.reorderEntries(entryIds));
    if (next) setState(next);
    return Boolean(next);
  };

  const moveEntry = async (id: string, to: number) => {
    const ids = entries.map((entry) => entry.id);
    const from = ids.indexOf(id);
    if (from < 0 || to < 0 || to >= ids.length) return false;
    if (to === from) return true;
    return reorderTo(arrayMove(ids, from, to));
  };

  const setCollapsedEntries = async (ids: string[], collapsed: boolean) => {
    if (!ids.length) return;
    const next = await run(() => api.setCollapsed(ids, collapsed));
    if (next) setState(next);
  };

  const removeEntries = async (rawIds: string[]) => {
    const unique = [...new Set(rawIds)];
    const modIds = unique.filter((id) => modById.has(id));
    const sepIds = unique.filter((id) => separatorIds.has(id));
    const total = modIds.length + sepIds.length;
    if (!total) return;
    let message: string;
    if (total === 1) {
      if (modIds.length) {
        message = t("mods.confirm.remove", { name: modById.get(modIds[0])!.name });
      } else {
        const separator = separatorEntries.find((entry) => entry.id === sepIds[0])!;
        message = t("mods.separator.removeConfirm", { name: separator.name });
      }
    } else if (sepIds.length === 0) {
      message = tp("mods.confirm.removeSelected", modIds.length);
    } else {
      message = tp("mods.confirm.removeSelectedEntries", total);
    }
    const confirmed = await confirmDialog(message, t("common.action.remove"));
    if (!confirmed) return;
    const next = await run(
      async () => {
        let result: AppState | null = null;
        if (modIds.length) {
          result = modIds.length === 1 ? await api.removeMod(modIds[0]) : await api.removeMods(modIds);
        }
        for (const separatorId of sepIds) {
          result = await api.removeSeparator(separatorId);
        }
        return result ?? (await api.getState());
      },
      {
        busy: t("mods.busy.removing"),
        success: modIds.length > 1 && sepIds.length === 0 ? tp("mods.toast.removed", modIds.length) : undefined,
      },
    );
    if (!next) {
      await refresh();
      return;
    }
    setState(next);
    if (selectedMod && unique.includes(selectedMod)) setSelectedMod(null);
    setEditFor(null);
    exitSelecting();
  };

  const removeChecked = async () => {
    await removeEntries([...checked]);
  };

  const rescan = async () => {
    const next = await run(() => api.rescanState(), {
      busy: t("mods.busy.rescanning"),
      success: t("mods.toast.rescanned"),
    });
    if (next) setState(next);
  };

  const createSeparator = async (name: string) => {
    if (!createDialog) return;
    const previousIds = new Set(separatorEntries.map((sep) => sep.id));
    const next = await run(() => api.createSeparator(name, createDialog.aboveId));
    if (!next) return;
    setState(next);
    const added = next.entries.find(
      (entry): entry is SeparatorEntry => entry.kind === "separator" && !previousIds.has(entry.id),
    );
    if (added) setSelectedMod(added.id);
    setCreateDialog(null);
  };

  const renameSeparator = async (separator: SeparatorEntry, name: string) => {
    const previousIds = new Set(separatorEntries.map((sep) => sep.id));
    const next = await run(() => api.renameSeparator(separator.id, name));
    if (!next) return;
    setState(next);
    const renamed = next.entries.find(
      (entry): entry is SeparatorEntry =>
        entry.kind === "separator" && (entry.id === separator.id || !previousIds.has(entry.id)),
    );
    if (selectedMod === separator.id && renamed) setSelectedMod(renamed.id);
    setRenameDialog(null);
  };

  const applySeparatorColor = async (separator: SeparatorEntry, color: string | null) => {
    const next = await run(() => api.setSeparatorColor(separator.id, color));
    if (!next) return;
    setState(next);
    setColorDialog(null);
  };

  const openSendDialog = (
    ids: string[],
    excludeSeparatorId?: string,
    separatorName?: string,
  ) => {
    const validIds = ids.filter((id) => modById.has(id) || separatorIds.has(id));
    const targets = separatorEntries.filter((separator) => separator.id !== excludeSeparatorId);
    if (!validIds.length || targets.length === 0) return;
    setSendDialog({ ids: validIds, excludeSeparatorId, separatorName });
  };

  const sendToSeparator = async (separatorId: string) => {
    if (!sendDialog) return;
    const next = await run(() => api.sendModsToSeparator(sendDialog.ids, separatorId));
    if (!next) return;
    setState(next);
    setSendDialog(null);
  };

  const openModMenu = (
    mod: ModView,
    x: number,
    y: number,
    trigger?: HTMLElement | null,
    returnFocus?: HTMLElement | null,
  ) => {
    if (modMenu.open && modMenu.openKey === mod.id) {
      modMenu.close("toggle");
      return;
    }
    // Right-click only targets the mod; the details panel opens on left click
    // or from the "Open" entry. Right-click opens at the pointer while the
    // shared controller tracks the row for context toggling, including menus
    // opened from the row button or keyboard.
    modMenu.openAt(x, y, {
      key: mod.id,
      trigger: trigger ?? undefined,
      returnFocus: returnFocus ?? undefined,
      align: "start",
      keyboard: false,
      contextMenu: true,
    });
  };

  const openSeparatorMenu = (
    separator: SeparatorEntry,
    x: number,
    y: number,
    trigger?: HTMLElement | null,
    returnFocus?: HTMLElement | null,
  ) => {
    const key = separatorMenuKey(separator.id);
    if (modMenu.open && modMenu.openKey === key) {
      modMenu.close("toggle");
      return;
    }
    modMenu.openAt(x, y, {
      key,
      trigger: trigger ?? undefined,
      returnFocus: returnFocus ?? undefined,
      align: "start",
      keyboard: false,
      contextMenu: true,
    });
  };

  const openBackgroundMenu = (
    x: number,
    y: number,
    trigger?: HTMLElement | null,
    returnFocus?: HTMLElement | null,
  ) => {
    const key = MENU_KEY_BACKGROUND;
    if (modMenu.open && modMenu.openKey === key) {
      modMenu.close("toggle");
      return;
    }
    modMenu.openAt(x, y, {
      key,
      trigger: trigger ?? undefined,
      returnFocus: returnFocus ?? undefined,
      align: "start",
      keyboard: false,
      contextMenu: true,
    });
  };

  const openTab = (mod: ModView, tab: ModTab) => {
    setSelectedMod(mod.id);
    setModTab(tab);
  };

  const checkOneMod = async (mod: ModView) => {
    const next = await run(() => api.checkUpdates(mod.id), { busy: t("mods.busy.checkingUpdates") });
    if (!next) return;
    setState(next);
    const current = next.mods.find((m) => m.id === mod.id);
    if (current?.update?.available) {
      toast("info", t("mods.menu.updateFound", { v: current.update.latestVersion ?? "?" }));
    } else {
      toast("success", t("mods.menu.upToDate"));
    }
  };

  const updateFromNexus = async (mod: ModView) => {
    const premium = !!state.nexusUser?.isPremium && !!mod.update?.latestFileId;
    await run(() => api.nexusUpdateMod(mod.id));
    toast("info", premium ? t("mods.detail.updateDownloading") : t("mods.detail.nexusOpened"));
  };

  const reinstallFromArchive = async (mod: ModView) => {
    const file = await open({
      title: t("mods.detail.reinstallTitle", { name: mod.name }),
      filters: [{ name: t("mods.fileFilter"), extensions: ["zip", "7z", "rar", "pak", "utoc", "ucas", "dll", "asi"] }],
    });
    if (typeof file !== "string") return;
    const next = await run(() => api.reinstallMod(mod.id, file), {
      busy: t("mods.busy.replacing"),
      success: t("mods.toast.replaced"),
    });
    if (next) setState(next);
  };

  const reinstallFromDownload = async (mod: ModView) => {
    const next = await run(() => api.reinstallFromDownload(mod.id), {
      busy: t("mods.busy.reinstalling"),
      success: t("mods.toast.reinstalled"),
    });
    if (next) setState(next);
  };

  const onDragEnd = async (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const activeId = String(e.active.id);
    const overId = String(e.over.id);
    const ids = entries.map((entry) => entry.id);
    const from = ids.indexOf(activeId);
    const to = ids.indexOf(overId);
    if (from < 0 || to < 0) return;
    const activeEntry = entries[from];
    const overEntry = entries[to];
    if (activeEntry.kind === "mod" && overEntry.kind === "separator") {
      const remaining = ids.filter((id) => id !== activeId);
      const separatorIndex = remaining.indexOf(overId);
      let insertAt = remaining.length;
      for (let i = separatorIndex + 1; i < remaining.length; i++) {
        if (entryById.get(remaining[i])?.kind === "separator") {
          insertAt = i;
          break;
        }
      }
      remaining.splice(insertAt, 0, activeId);
      await reorderTo(remaining);
      return;
    }
    await reorderTo(arrayMove(ids, from, to));
  };

  const menuGroups = (entry: { mod: ModView; ids: string[] }): DropdownItem[][] => {
    const mod = entry.mod;
    if (entry.ids.length > 1) {
      const selectedModIds = entry.ids.filter((id) => modById.has(id));
      return [
        [
          { key: "enable", label: t("common.action.enable"), icon: <Check size={14} />, onSelect: () => void toggleMods(selectedModIds, true) },
          { key: "disable", label: t("common.action.disable"), icon: <X size={14} />, onSelect: () => void toggleMods(selectedModIds, false) },
          ...(separatorEntries.length > 0 && selectedModIds.length > 0
            ? [
                {
                  key: "send",
                  label: t("mods.separator.send"),
                  icon: <FolderInput size={14} />,
                  onSelect: () => openSendDialog(selectedModIds),
                },
              ]
            : []),
          {
            key: "remove",
            label: t("common.action.remove"),
            icon: <Trash2 size={14} />,
            danger: true,
            onSelect: () => void removeEntries(entry.ids),
          },
        ],
      ];
    }

    const index = entries.findIndex((item) => item.id === mod.id);
    const nexusReady = !!state.nexusEnabled && !!state.settings.nexusApiKey;
    const nexus = mod.nexus;
    return [
      [
        {
          key: "open",
          label: t("common.action.open"),
          icon: <PanelRight size={14} />,
          onSelect: () => openTab(mod, "overview"),
        },
        {
          key: "toggle",
          label: mod.enabled ? t("common.action.disable") : t("common.action.enable"),
          icon: mod.enabled ? <X size={14} /> : <Check size={14} />,
          onSelect: () => void toggleMods([mod.id], !mod.enabled),
        },
      ],
      [
        ...(mod.layout.groups.length > 0
          ? [
              {
                key: "options",
                label: t("mods.menu.options"),
                icon: <Settings2 size={14} />,
                onSelect: () => setOptionsFor(mod.id),
              },
            ]
          : []),
        {
          key: "files",
          label: t("mods.menu.files"),
          icon: <FolderTree size={14} />,
          onSelect: () => openTab(mod, "files"),
        },
        {
          key: "config",
          label: t("mods.menu.config"),
          icon: <FileCog size={14} />,
          onSelect: () => openTab(mod, "config"),
        },
      ],
      draggable
        ? [
            ...(index > 0
              ? [
                  {
                    key: "up",
                    label: t("mods.menu.moveUp"),
                    icon: <ChevronUp size={14} />,
                    onSelect: () => void moveEntry(mod.id, index - 1),
                  },
                  {
                    key: "top",
                    label: t("mods.menu.moveTop"),
                    icon: <ChevronsUp size={14} />,
                    onSelect: () => void moveEntry(mod.id, 0),
                  },
                ]
              : []),
            ...(index >= 0 && index < entries.length - 1
              ? [
                  {
                    key: "down",
                    label: t("mods.menu.moveDown"),
                    icon: <ChevronDown size={14} />,
                    onSelect: () => void moveEntry(mod.id, index + 1),
                  },
                  {
                    key: "bottom",
                    label: t("mods.menu.moveBottom"),
                    icon: <ChevronsDown size={14} />,
                    onSelect: () => void moveEntry(mod.id, entries.length - 1),
                  },
                ]
              : []),
            {
              key: "create-above",
              label: t("mods.separator.createAbove"),
              icon: <FolderTree size={14} />,
              onSelect: () => setCreateDialog({ aboveId: mod.id }),
            },
          ]
        : [],
      separatorEntries.length > 0
        ? [
            {
              key: "send",
              label: t("mods.separator.send"),
              icon: <FolderInput size={14} />,
              onSelect: () => openSendDialog([mod.id]),
            },
          ]
        : [],
      nexusReady
        ? [
            {
              key: "check",
              label: t("mods.action.checkUpdates"),
              icon: <RefreshCw size={14} />,
              onSelect: () => void checkOneMod(mod),
            },
            ...(mod.update?.available
              ? [
                  {
                    key: "update",
                    label: t("mods.detail.newVersion"),
                    icon: <Sparkles size={14} />,
                    onSelect: () => void updateFromNexus(mod),
                  },
                ]
              : []),
          ]
        : [],
      [
        {
          key: "reinstall",
          label: t("mods.menu.reinstallArchive"),
          icon: <RefreshCcw size={14} />,
          onSelect: () => void reinstallFromArchive(mod),
        },
        ...(mod.archiveName
          ? [
              {
                key: "download",
                label: t("mods.detail.reinstallFromDownload"),
                icon: <ArchiveRestore size={14} />,
                onSelect: () => void reinstallFromDownload(mod),
              },
            ]
          : []),
      ],
      [
        {
          key: "folder",
          label: t("common.action.openFolder"),
          icon: <FolderOpen size={14} />,
          onSelect: () => void run(() => api.openLocation(`mod:${mod.id}`)),
        },
        ...(nexus
          ? [
              {
                key: "nexus",
                label: t("mods.menu.openNexus"),
                icon: <ExternalLink size={14} />,
                onSelect: () => {
                  if (nexus) void run(() => api.openUrl(nexusModUrl(nexus.modId)));
                },
              },
            ]
          : []),
      ],
      [
        {
          key: "edit",
          label: t("mods.detail.editTitle"),
          icon: <Pencil size={14} />,
          onSelect: () => {
            setSelectedMod(mod.id);
            setEditFor(mod.id);
          },
        },
        {
          key: "remove",
          label: t("common.action.remove"),
          icon: <Trash2 size={14} />,
          danger: true,
          onSelect: () => void removeEntries([mod.id]),
        },
      ],
    ];
  };

  const separatorMenuGroups = (separator: SeparatorEntry): DropdownItem[][] => {
    const index = entries.findIndex((entry) => entry.id === separator.id);
    const collapseDisabled = !collapsible || filtering;
    const collapseHint = !collapsible
      ? t("mods.separator.collapseUnavailable")
      : filtering
        ? t("mods.separator.collapseFiltered")
        : undefined;
    const moveDisabled = !draggable;
    const moveHint = moveDisabled ? t("mods.separator.moveUnavailable") : undefined;
    const createHint = moveDisabled ? t("mods.separator.createUnavailable") : undefined;
    const allIds = separatorEntries.map((entry) => entry.id);
    const otherIds = allIds.filter((id) => id !== separator.id);
    const atTop = index <= 0;
    const atBottom = index < 0 || index >= entries.length - 1;
    const sendDisabled = moveDisabled || separatorEntries.length <= 1;
    const sendHint = moveDisabled
      ? moveHint
      : separatorEntries.length <= 1
        ? t("mods.separator.sendNoTargets")
        : undefined;
    return [
      [
        {
          key: "rename",
          label: t("mods.separator.rename"),
          icon: <Pencil size={14} />,
          onSelect: () => setRenameDialog(separator),
        },
        {
          key: "create",
          label: t("mods.separator.create"),
          icon: <Plus size={14} />,
          disabled: moveDisabled,
          hint: createHint,
          submenu: [
            {
              key: "create-above",
              label: t("mods.separator.menuAbove"),
              icon: <ChevronUp size={14} />,
              disabled: moveDisabled,
              hint: createHint,
              onSelect: () => setCreateDialog({ aboveId: separator.id }),
            },
            {
              key: "create-below",
              label: t("mods.separator.menuBelow"),
              icon: <ChevronDown size={14} />,
              disabled: moveDisabled,
              hint: createHint,
              onSelect: () => setCreateDialog({ aboveId: entries[index + 1]?.id ?? null }),
            },
          ],
        },
      ],
      [
        {
          key: "color",
          label: t("mods.separator.selectColor"),
          icon: <Palette size={14} />,
          onSelect: () => setColorDialog(separator),
        },
        {
          key: "move",
          label: t("mods.separator.moveMenu"),
          icon: <Move size={14} />,
          disabled: moveDisabled,
          hint: moveHint,
          submenu: [
            {
              key: "up",
              label: t("mods.menu.moveUp"),
              icon: <ChevronUp size={14} />,
              disabled: moveDisabled || atTop,
              hint: moveHint,
              onSelect: () => void moveEntry(separator.id, index - 1),
            },
            {
              key: "top",
              label: t("mods.menu.moveTop"),
              icon: <ChevronsUp size={14} />,
              disabled: moveDisabled || atTop,
              hint: moveHint,
              onSelect: () => void moveEntry(separator.id, 0),
            },
            {
              key: "down",
              label: t("mods.menu.moveDown"),
              icon: <ChevronDown size={14} />,
              disabled: moveDisabled || atBottom,
              hint: moveHint,
              onSelect: () => void moveEntry(separator.id, index + 1),
            },
            {
              key: "bottom",
              label: t("mods.menu.moveBottom"),
              icon: <ChevronsDown size={14} />,
              disabled: moveDisabled || atBottom,
              hint: moveHint,
              onSelect: () => void moveEntry(separator.id, entries.length - 1),
            },
            {
              key: "priority",
              label: t("mods.separator.moveToPriority"),
              icon: <ArrowRight size={14} />,
              separated: true,
              disabled: moveDisabled,
              hint: moveHint,
              onSelect: () => setPriorityDialog(separator),
            },
            {
              key: "send",
              label: t("mods.separator.sendAction"),
              icon: <FolderInput size={14} />,
              disabled: sendDisabled,
              hint: sendHint,
              onSelect: () => openSendDialog([separator.id], separator.id, separator.name),
            },
          ],
        },
        {
          key: "collapse",
          label: t("mods.separator.collapseMenu"),
          icon: <ChevronsDown size={14} />,
          submenu: [
            {
              key: "collapse-toggle",
              label: separator.collapsed ? t("mods.separator.expandAction") : t("mods.separator.collapseAction"),
              icon: separator.collapsed ? <ChevronsUp size={14} /> : <ChevronsDown size={14} />,
              disabled: collapseDisabled,
              hint: collapseHint,
              onSelect: () => void setCollapsedEntries([separator.id], !separator.collapsed),
            },
            {
              key: "collapse-others",
              label: t("mods.separator.collapseOthers"),
              icon: <ChevronsDown size={14} />,
              disabled: collapseDisabled || otherIds.length === 0,
              hint: collapseHint,
              onSelect: () => void setCollapsedEntries(otherIds, true),
            },
            {
              key: "collapse-all",
              label: t("mods.separator.collapseAll"),
              icon: <ChevronsDown size={14} />,
              separated: true,
              disabled: collapseDisabled || allIds.length === 0,
              hint: collapseHint,
              onSelect: () => void setCollapsedEntries(allIds, true),
            },
            {
              key: "expand-all",
              label: t("mods.separator.expandAll"),
              icon: <ChevronsUp size={14} />,
              disabled: collapseDisabled || allIds.length === 0,
              hint: collapseHint,
              onSelect: () => void setCollapsedEntries(allIds, false),
            },
          ],
        },
      ],
      [
        {
          key: "info",
          label: t("mods.separator.info"),
          icon: <Info size={14} />,
          onSelect: () => setInfoDialog(separator),
        },
      ],
      [
        {
          key: "remove",
          label: t("mods.separator.remove"),
          icon: <Trash2 size={14} />,
          danger: true,
          onSelect: () => void removeEntries([separator.id]),
        },
      ],
    ];
  };

  const backgroundMenuGroups = (): DropdownItem[][] => {
    const allIds = separatorEntries.map((entry) => entry.id);
    const collapseDisabled = !collapsible || filtering;
    const collapseHint = !collapsible
      ? t("mods.separator.collapseUnavailable")
      : filtering
        ? t("mods.separator.collapseFiltered")
        : undefined;
    return [
      ...(draggable
        ? [
            [
              {
                key: "create",
                label: t("mods.separator.create"),
                icon: <FolderTree size={14} />,
                onSelect: () => setCreateDialog({ aboveId: null }),
              },
            ],
          ]
        : []),
      [
        {
          key: "collapse-all",
          label: t("mods.separator.collapseAll"),
          icon: <ChevronsDown size={14} />,
          disabled: collapseDisabled || allIds.length === 0,
          hint: collapseHint,
          onSelect: () => void setCollapsedEntries(allIds, true),
        },
        {
          key: "expand-all",
          label: t("mods.separator.expandAll"),
          icon: <ChevronsUp size={14} />,
          disabled: collapseDisabled || allIds.length === 0,
          hint: collapseHint,
          onSelect: () => void setCollapsedEntries(allIds, false),
        },
      ],
    ];
  };

  // Groups keep separators consistent after inapplicable entries are dropped.
  const menuItems = (groups: DropdownItem[][]): DropdownItem[] => {
    const nonEmpty = groups.filter((group) => group.length > 0);
    return nonEmpty.flatMap((group, groupIndex) =>
      group.map((item, itemIndex) => (groupIndex > 0 && itemIndex === 0 ? { ...item, separated: true } : item)),
    );
  };

  const addFiles = async () => {
    const files = await open({
      multiple: true,
      title: t("mods.action.addMany"),
      filters: [{ name: t("mods.fileFilter"), extensions: ["zip", "7z", "rar", "pak", "utoc", "ucas", "dll", "asi"] }],
    });
    if (files) install(Array.isArray(files) ? files : [files]);
  };

  return (
    <div className="flex h-full">
      <section className="flex min-w-0 flex-1 flex-col">
        <div className="px-5 pt-4">
          <PageHeader title={t("shell.nav.mods")} />
        </div>
        <div className="flex flex-wrap items-center gap-2 px-5 pb-3">
          <Button variant="primary" icon={<FilePlus2 size={16} />} onClick={addFiles}>
            {t("mods.action.add")}
          </Button>
          <Button icon={<RefreshCcw size={15} />} onClick={() => void rescan()}>
            {t("common.action.refresh")}
          </Button>
          {state.nexusEnabled && state.settings.nexusApiKey && (
            <Button
              icon={<RefreshCw size={15} />}
              onClick={async () => {
                const next = await run(() => api.checkUpdates(), { busy: t("mods.busy.checkingUpdates") });
                if (next) {
                  setState(next);
                  const n = next.mods.filter((m) => m.update?.available).length;
                  toast(n ? "info" : "success", n ? tp("mods.toast.updatesAvailable", n) : t("mods.toast.allUpToDate"));
                }
              }}
            >
              {t("mods.action.checkUpdates")}
            </Button>
          )}
          <Button
            icon={<ListChecks size={15} />}
            variant={selecting ? "primary" : "secondary"}
            disabled={!selecting && entries.length === 0}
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
          <Input
            className="ml-auto w-64"
            size="md"
            leadingIcon={<Search size={15} />}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("mods.search.placeholder")}
            aria-label={t("mods.search.placeholder")}
          />
        </div>

        <div className="flex flex-wrap items-center gap-1 px-5 pb-3">
          {filters
            .filter((f) => f.id !== "updates" || state.nexusEnabled)
            .map((f) => (
              <PillFilter key={f.id} active={filter === f.id} onClick={() => setFilter(f.id)}>
                {t(f.label)}
                {f.id === "updates" && updates > 0 && <span className="ml-1 font-mono">{updates}</span>}
              </PillFilter>
            ))}
          {filtering && (
            <>
              <span className="ml-3 text-xs text-dim">{t("mods.separator.modeLabel")}</span>
              {separatorModes.map((mode) => (
                <PillFilter key={mode.id} active={sepMode === mode.id} onClick={() => setSepMode(mode.id)}>
                  {t(mode.label)}
                </PillFilter>
              ))}
            </>
          )}
          <span className="ml-auto text-xs text-dim">
            {t("mods.summary.active", { n: active, total: mods.length })}
            {!draggable && mods.length > 0 && !selecting && " · " + t("mods.sort.filterHint")}
          </span>
        </div>

        {selecting && (
          <Panel className="mx-5 mb-3 flex flex-wrap items-center gap-2 px-3! py-2!">
            <span className="text-xs font-medium">{t("mods.selection.count", { n: checked.size })}</span>
            <Button size="sm" variant="ghost" onClick={selectAllVisible}>
              {t("mods.selection.selectAll")}
            </Button>
            <Button size="sm" variant="ghost" disabled={!checked.size} onClick={clearSelection}>
              {t("mods.selection.clear")}
            </Button>
            <div className="ml-auto flex flex-wrap items-center gap-2">
              {separatorEntries.length > 0 && (
                <Button
                  size="sm"
                  variant="ghost"
                  icon={<FolderInput size={14} />}
                  disabled={!checkedModIds.length}
                  onClick={() => openSendDialog(checkedModIds)}
                >
                  {t("mods.separator.send")}
                </Button>
              )}
              <Button size="sm" disabled={!checkedModIds.length} onClick={() => bulkToggle(true)}>
                {t("mods.selection.enable")}
              </Button>
              <Button size="sm" disabled={!checkedModIds.length} onClick={() => bulkToggle(false)}>
                {t("mods.selection.disable")}
              </Button>
              <Button size="sm" variant="danger" icon={<Trash2 size={14} />} disabled={!checked.size} onClick={removeChecked}>
                {t("mods.selection.remove")}
              </Button>
              <Button size="sm" variant="ghost" onClick={exitSelecting}>
                {t("common.action.done")}
              </Button>
            </div>
          </Panel>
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
        {duplicatePair && (
          <Banner
            tone="accent"
            action={
              <Button
                size="sm"
                onClick={async () => {
                  const generated = /(_| )p$/i.test(duplicatePair[0].name) ? duplicatePair[0] : duplicatePair[1];
                  const base = generated.id === duplicatePair[0].id ? duplicatePair[1] : duplicatePair[0];
                  const next = await run(() => api.attachGenerated(generated.id, base.id), { busy: t("mods.busy.linkingPatch") });
                  if (next) {
                    setState(next);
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

        <div className="relative min-h-0 flex-1">
          <div
            ref={scrollRef}
            onContextMenu={(e) => {
              if (e.defaultPrevented) return;
              if ((e.target as Element | null)?.closest?.("[data-mod-id], [data-separator-id]")) return;
              e.preventDefault();
              openBackgroundMenu(e.clientX, e.clientY, e.currentTarget, null);
            }}
            className="mod-list-scroll h-full overflow-y-auto border-t border-line"
          >
            {entries.length === 0 ? (
              <Empty icon={<Package size={44} />} title={t("mods.empty.title")}>
                {state.nexusEnabled ? t("mods.empty.bodyNexus") : t("mods.empty.body")}
              </Empty>
            ) : rows.length === 0 ? (
              <Empty icon={<Search size={40} />} title={t("mods.empty.noResults")} />
            ) : (
              <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
                <SortableContext items={visibleEntryIds} strategy={verticalListSortingStrategy}>
                  {rows.map((row) => {
                    if (row.kind === "separator") {
                      const separator = row.separator;
                      const expanded = !collapsible || filtering || !separator.collapsed;
                      const summary =
                        s.separatorSummary && collapsible && !filtering && separator.collapsed
                          ? summaryBySeparator.get(separator.id) ?? null
                          : null;
                      return (
                        <SeparatorRow
                          key={`separator:${separator.id}`}
                          separator={separator}
                          count={row.count}
                          expanded={expanded}
                          collapsible={collapsible}
                          filtering={filtering}
                          selected={selectedMod === separator.id}
                          checked={checked.has(separator.id)}
                          selecting={selecting}
                          draggable={draggable}
                          summary={summary}
                          onToggleCollapse={() => {
                            if (collapsible && !filtering) {
                              void setCollapsedEntries([separator.id], !separator.collapsed);
                            }
                          }}
                          onToggleCheck={(shift) => toggleChecked(separator.id, shift)}
                          onSelect={() => setSelectedMod(separator.id)}
                          menuTriggerProps={modMenu.triggerProps(separatorMenuKey(separator.id))}
                          onContextMenu={(x, y, trigger, returnFocus) =>
                            openSeparatorMenu(separator, x, y, trigger, returnFocus)
                          }
                        />
                      );
                    }
                    const m = row.mod;
                    return (
                      <ModRow
                        key={`mod:${m.id}`}
                        mod={m}
                        selected={m.id === selectedMod}
                        draggable={draggable}
                        selecting={selecting}
                        checked={checked.has(m.id)}
                        onToggle={(shift) => toggleChecked(m.id, shift)}
                        menuTriggerProps={modMenu.triggerProps(m.id)}
                        onContextMenu={(x, y, trigger, returnFocus) => openModMenu(m, x, y, trigger, returnFocus)}
                      />
                    );
                  })}
                </SortableContext>
              </DndContext>
            )}
            {entries.length > 1 && <p className="px-5 py-4 text-xs leading-relaxed text-dim">{t("mods.sort.hint")}</p>}
          </div>
          <ModListScrollbar containerRef={scrollRef} rows={rows} marks={markDescriptors} />
        </div>
      </section>
      {selected && <ModDetail key={selected.id} mod={selected} />}
      {modMenu.open && menuMod ? (
        modMenu.renderMenu({
          heading:
            menuIds.length > 1
              ? menuIds.every((id) => modById.has(id))
                ? tp("mods.menu.selected", menuIds.length)
                : t("mods.selection.count", { n: menuIds.length })
              : menuMod.name,
          items: menuItems(menuGroups({ mod: menuMod, ids: menuIds })),
        })
      ) : modMenu.open && modMenu.openKey === MENU_KEY_BACKGROUND ? (
        modMenu.renderMenu({
          items: menuItems(backgroundMenuGroups()),
        })
      ) : modMenu.open && menuSeparator ? (
        modMenu.renderMenu({
          heading: menuSeparator.name,
          items: menuItems(separatorMenuGroups(menuSeparator)),
        })
      ) : null}
      {createDialog && (
        <NameDialog
          key={`create:${createDialog.aboveId ?? "end"}`}
          title={t("mods.separator.createTitle")}
          initial=""
          submitLabel={t("common.action.create")}
          onCancel={() => setCreateDialog(null)}
          onSubmit={(name) => createSeparator(name)}
        />
      )}
      {renameDialog && (
        <NameDialog
          key={`rename:${renameDialog.id}`}
          title={t("mods.separator.renameTitle")}
          initial={renameDialog.name}
          submitLabel={t("common.action.rename")}
          onCancel={() => setRenameDialog(null)}
          onSubmit={(name) => renameSeparator(renameDialog, name)}
        />
      )}
      {colorDialog && (
        <ColorModal
          key={`color:${colorDialog.id}`}
          title={t("mods.separator.colorTitle", { name: colorDialog.name })}
          initialColor={colorDialog.color}
          onCancel={() => setColorDialog(null)}
          onReset={() => void applySeparatorColor(colorDialog, null)}
          onApply={(color) => void applySeparatorColor(colorDialog, color)}
        />
      )}
      {sendDialog && (
        <Modal
          title={t("mods.separator.sendTitle")}
          onClose={() => setSendDialog(null)}
          width="max-w-md"
          footer={
            <Button variant="ghost" onClick={() => setSendDialog(null)}>
              {t("common.action.cancel")}
            </Button>
          }
        >
          <p className="mb-3 text-sm text-muted">
            {sendDialog.excludeSeparatorId
              ? t("mods.separator.sendSeparatorHint", { name: sendDialog.separatorName ?? "" })
              : t("mods.separator.sendHint")}
          </p>
          <div className="space-y-1">
            {separatorEntries
              .filter((separator) => separator.id !== sendDialog.excludeSeparatorId)
              .map((separator) => (
                <Button
                  key={separator.id}
                  variant="ghost"
                  className="w-full justify-start! gap-2"
                  onClick={() => void sendToSeparator(separator.id)}
                >
                  <span
                    className="h-3 w-3 shrink-0 rounded-sm border border-line-strong"
                    style={{ backgroundColor: separator.color ?? "transparent" }}
                  />
                  <span className="truncate">{separator.name}</span>
                  <span className="ml-auto shrink-0 font-mono text-xs text-dim">
                    {childrenBySeparator.get(separator.id)?.length ?? 0}
                  </span>
                </Button>
              ))}
          </div>
        </Modal>
      )}
      {priorityDialog && (
        <PriorityDialog
          key={`priority:${priorityDialog.id}:${priorityDialog.priority}`}
          separator={priorityDialog}
          max={entries.length}
          onCancel={() => setPriorityDialog(null)}
          onSubmit={async (position) => {
            if (await moveEntry(priorityDialog.id, position - 1)) setPriorityDialog(null);
          }}
        />
      )}
      {infoDialog && (
        <SeparatorInfoDialog
          key={`info:${infoDialog.id}`}
          separator={infoDialog}
          modCount={childrenBySeparator.get(infoDialog.id)?.length ?? 0}
          enabledCount={(childrenBySeparator.get(infoDialog.id) ?? []).filter((mod) => mod.enabled).length}
          onClose={() => setInfoDialog(null)}
        />
      )}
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
    <div className={`mx-5 mb-3 flex items-center gap-3 rounded-md border px-3.5 py-2.5 text-sm leading-snug ${cls}`}>
      <AlertTriangle size={16} className={tone === "info" ? "text-info" : tone === "danger" ? "text-danger" : "text-accent"} />
      <p className="flex-1">{children}</p>
      {action}
    </div>
  );
}
