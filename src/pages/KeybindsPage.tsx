import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Keyboard, Pencil, Search } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { comboId } from "../keys";
import { KeyCapture, KeyChip } from "../components/KeyCapture";
import { Badge, Checkbox, Empty, IconButton, Input, PageHeader, Panel, SectionTitle } from "../components/ui";
import type { Binding } from "../types";
import { t, tp, type MessageKey } from "../i18n";

const sourceLabel: Record<Binding["source"], { label: MessageKey; tone: "neutral" | "info" | "accent" | "ok" }> = {
  ue4ss: { label: "keybinds.source.ue4ss", tone: "info" },
  config: { label: "keybinds.source.config", tone: "neutral" },
  mcm: { label: "keybinds.source.mcm", tone: "accent" },
  game: { label: "keybinds.source.game", tone: "ok" },
};

export function KeybindsPage() {
  const { run, refresh, toast } = useStore();
  const [list, setList] = useState<Binding[] | null>(null);
  const [query, setQuery] = useState("");
  const [onlyActive, setOnlyActive] = useState(true);
  const [editing, setEditing] = useState<Binding | null>(null);

  useEffect(() => {
    run(() => api.getKeybinds()).then((l) => l && setList(l));
  }, [run]);

  // Same combination used by more than one active binding.
  const conflicts = useMemo(() => {
    const map = new Map<string, Binding[]>();
    for (const b of list ?? []) {
      if (!b.enabled) continue;
      const id = comboId(b.key, b.modifiers);
      map.set(id, [...(map.get(id) ?? []), b]);
    }
    return new Map([...map].filter(([, v]) => new Set(v.map((b) => `${b.modName}|${b.action}`)).size > 1));
  }, [list]);

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const map = new Map<string, Binding[]>();
    for (const b of list ?? []) {
      if (onlyActive && !b.enabled) continue;
      if (q && !`${b.modName} ${b.action} ${b.key}`.toLowerCase().includes(q)) continue;
      map.set(b.modName, [...(map.get(b.modName) ?? []), b]);
    }
    // Game defaults last.
    return [...map].sort((a, b) => (a[1][0].source === "game" ? 1 : 0) - (b[1][0].source === "game" ? 1 : 0) || a[0].localeCompare(b[0]));
  }, [list, query, onlyActive]);

  const save = async (b: Binding, key: string, modifiers: string[]) => {
    setEditing(null);
    const l = await run(() => api.rebindKey(b, key, modifiers));
    if (l) {
      setList(l);
      await refresh();
      toast("success", b.source === "mcm" ? t("keybinds.toast.mcmSaved") : t("keybinds.toast.changed"));
    }
  };

  const modConflicts = [...conflicts.values()].filter((v) => v.some((b) => b.source !== "game")).length;
  const onlyActiveLabel = t("keybinds.onlyActive");

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <PageHeader
          title={t("shell.nav.keybinds")}
          description={
            <>
              {t("keybinds.intro.before")}
              <code className="type-mono-code-path text-text-primary">RegisterKeyBind</code>
              {t("keybinds.intro.after")}
            </>
          }
        />

        <div className="mt-5 flex items-center gap-3">
          <Input
            className="w-72"
            size="md"
            leadingIcon={<Search size={15} />}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("keybinds.search.placeholder")}
            aria-label={t("keybinds.search.label")}
          />
          <span
            className="flex cursor-pointer items-center gap-2 type-ui-body text-text-secondary"
            onClick={() => setOnlyActive((value) => !value)}
          >
            <Checkbox checked={onlyActive} onChange={setOnlyActive} label={onlyActiveLabel} />
            <span>{onlyActiveLabel}</span>
          </span>
          {modConflicts > 0 && (
            <span className="ml-auto flex items-center gap-1.5 type-ui-body text-danger">
              <AlertTriangle size={15} /> {tp("keybinds.conflict.summary", modConflicts)}
            </span>
          )}
        </div>

        {list === null ? (
          <p className="mt-8 type-ui-body text-text-secondary">{t("keybinds.scanning")}</p>
        ) : groups.length === 0 || list.every((b) => b.source === "game") ? (
          <Empty icon={<Keyboard size={44} />} title={t("keybinds.empty.title")}>
            {t("keybinds.empty.body")}
          </Empty>
        ) : null}

        <div className="mt-6 space-y-6">
          {groups.map(([mod, items]) => (
            <section key={mod}>
              <SectionTitle secondary={items[0].source === "game" ? t("keybinds.conflictOnly") : undefined}>
                {mod}
              </SectionTitle>
              <Panel className="divide-y divide-border-subtle p-0!">
                {items.map((b) => {
                  const clash = conflicts.get(comboId(b.key, b.modifiers));
                  const others = clash?.filter((o) => o.id !== b.id) ?? [];
                  return (
                    <div key={b.id} className={`flex items-center gap-3 px-4 py-2.5 ${b.enabled ? "" : "opacity-50"}`}>
                      <div className="min-w-0 flex-1">
                        <div className="truncate type-ui-body">{b.action}</div>
                        {b.file && b.source !== "mcm" && (
                          <div className="truncate type-mono-code-path text-text-tertiary">
                            {b.file}:{b.line}
                          </div>
                        )}
                        {others.length > 0 && (
                          <div className="mt-0.5 type-ui-caption text-danger">
                            {t("keybinds.alsoUsedBy")} {others.map((o) => `${o.modName} (${o.action})`).join(", ")}
                          </div>
                        )}
                      </div>
                      <Badge tone={sourceLabel[b.source].tone}>{t(sourceLabel[b.source].label)}</Badge>
                      <KeyChip k={b.key} modifiers={b.modifiers} />
                      {b.editable ? (
                        <IconButton label={t("keys.changeKey")} onClick={() => setEditing(b)}>
                          <Pencil size={14} />
                        </IconButton>
                      ) : (
                        <span className="w-8" />
                      )}
                    </div>
                  );
                })}
              </Panel>
            </section>
          ))}
        </div>
      </div>
      {editing && (
        <KeyCapture
          title={`${editing.modName}: ${editing.action}`}
          source={editing.source}
          style={editing.style}
          allowModifiers={editing.source === "ue4ss"}
          onClose={() => setEditing(null)}
          onDone={(k, m) => save(editing, k, m)}
        />
      )}
    </div>
  );
}
