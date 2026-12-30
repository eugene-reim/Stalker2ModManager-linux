import { useRef, useState, type CSSProperties } from "react";
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  AlertTriangle,
  ArrowDownCircle,
  ArrowUpCircle,
  ChevronDown,
  ChevronRight,
  GripVertical,
  MoreVertical,
  Settings2,
  Sparkles,
} from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import {
  Badge,
  Button,
  Checkbox,
  IconButton,
  Toggle,
  kindLabel,
  separatorRowBackground,
  separatorRowForeground,
} from "../components/ui";
import type { DropdownTriggerProps } from "../components/Dropdown";
import { t, tp } from "../i18n";
import type { ModView } from "../types";
import type { SeparatorEntry, SeparatorSummary } from "./mods-list.mjs";

export function ModThumb({ mod, size = 36 }: { mod: ModView; size?: number }) {
  const [failed, setFailed] = useState(false);
  if (mod.pictureUrl && !failed) {
    return (
      <img
        src={mod.pictureUrl}
        alt=""
        onError={() => setFailed(true)}
        className="shrink-0 rounded-sm object-cover"
        style={{ width: size, height: size }}
      />
    );
  }
  return (
    <div
      className="flex shrink-0 items-center justify-center rounded-sm bg-elevated type-ui-label-strong text-text-secondary"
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

export function ModRow({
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
      className={`group flex h-[54px] cursor-default items-center gap-3 border-b border-l-2 border-border-subtle px-3 text-text-primary transition-colors ${
        selected ? "border-l-accent" : "border-l-transparent"
      } ${
        checked && selecting ? "bg-accent-soft" : selected ? "bg-elevated" : "hover:bg-control"
      } ${
        isDragging
          ? "relative z-10 bg-elevated shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)] ring-1 ring-accent/50"
          : ""
      } ${mod.enabled ? "" : "text-text-secondary"}`}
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
      <span className="w-7 text-right type-mono-keycap-metadata text-text-secondary">
        {String(mod.priority).padStart(2, "0")}
      </span>
      <Toggle
        checked={mod.enabled}
        label={mod.enabled ? t("common.action.disable") : t("common.action.enable")}
        onChange={(v) => toggleMods([mod.id], v)}
      />
      <ModThumb mod={mod} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className={`truncate type-ui-label-strong ${mod.enabled ? "text-text-primary" : ""}`}>{mod.name}</span>
          {mod.version && (
            <span className="shrink-0 type-mono-code-path text-text-secondary">v{mod.version.replace(/^v/i, "")}</span>
          )}
        </div>
        <div className="truncate type-ui-caption text-text-secondary">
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
          <span className="flex items-center gap-0.5 type-mono-keycap-metadata text-ok" title={tp("mods.row.wins", mod.conflicts.wins)}>
            <ArrowUpCircle size={13} />
            {mod.conflicts.wins}
          </span>
        )}
        {mod.enabled && mod.conflicts.loses > 0 && (
          <span className="flex items-center gap-0.5 type-mono-keycap-metadata text-danger" title={tp("mods.row.loses", mod.conflicts.loses)}>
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

export function SeparatorRow({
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
      className={`group flex h-10 cursor-default items-center gap-3 border-b border-l-2 border-border-subtle px-3 type-ui-body text-text-primary transition-colors ${
        selected
          ? "border-l-accent ring-1 ring-inset ring-accent/60"
          : "border-l-transparent hover:border-l-accent hover:ring-1 hover:ring-inset hover:ring-accent/40"
      } ${
        checked && selecting ? "bg-accent-soft" : selected ? "bg-elevated" : "hover:bg-control"
      } ${
        isDragging
          ? "relative z-10 bg-elevated shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)] ring-1 ring-accent/50"
          : ""
      }`}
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
      <span className="w-7 text-right type-mono-keycap-metadata">{String(separator.priority).padStart(2, "0")}</span>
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
      <span className="min-w-0 flex-1 truncate type-ui-label-strong" title={separator.name}>
        {separator.name}
      </span>
      <span className="shrink-0 type-mono-keycap-metadata" title={tp("mods.separator.mods", count)}>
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
