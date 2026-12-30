import { useEffect, useState } from "react";
import { ArrowRightLeft, ChevronRight, ShieldCheck, Swords } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Empty, IconButton, PageHeader, Panel, SectionTitle, TextButton } from "../components/ui";
import type { ConflictPair, ConflictReport } from "../types";
import { t, tp } from "../i18n";
import { conflictSwapOrder } from "./conflict-swap.mjs";

export function ConflictsPage() {
  const { state, run, setState, setPage, setSelectedMod } = useStore();
  const [report, setReport] = useState<ConflictReport | null>(null);
  const [expanded, setExpanded] = useState<string | null>(null);
  const key = state?.mods.map((m) => `${m.id}:${m.enabled}:${m.updatedAt}:${JSON.stringify(m.selection)}`).join("|");

  useEffect(() => {
    run(() => api.getConflicts()).then((r) => r && setReport(r));
  }, [key, run]);

  if (!state) return null;
  const nameOf = (id: string) => (id === "__overwrite__" ? t("overwrite.page.title") : (state.mods.find((m) => m.id === id)?.name ?? "?"));
  const prio = (id: string) => state.mods.find((m) => m.id === id)?.priority ?? 0;

  const swap = async (p: ConflictPair) => {
    // Move the loser directly after the winner in the full entry order so it
    // wins instead while separators stay in place.
    const ids = conflictSwapOrder(state.entries, p.winner, p.loser);
    const s = await run(() => api.reorderEntries(ids));
    if (s) setState(s);
  };

  const open = (id: string) => {
    if (id === "__overwrite__") {
      setPage("overwrite");
      return;
    }
    setSelectedMod(id);
    setPage("mods");
  };

  const pairs = report?.pairs ?? [];
  const involved = new Set(pairs.flatMap((p) => [p.winner, p.loser])).size;

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <PageHeader title={t("conflicts.title")} description={t("conflicts.description")} />

        {report === null ? (
          <p className="mt-8 type-ui-body text-text-secondary">{t("conflicts.analyzing")}</p>
        ) : pairs.length === 0 && report.errors.length === 0 ? (
          <div className="-mt-5">
            <Empty icon={<ShieldCheck size={44} className="text-ok" />} title={t("conflicts.empty.title")}>
              {t("conflicts.empty.description")}
            </Empty>
          </div>
        ) : (
          <>
            {pairs.length > 0 && (
              <div className="mt-6 flex items-center gap-2 type-ui-body">
                <Swords size={16} className="text-accent" />
                <span>
                  {tp("conflicts.summary", pairs.length, { m: involved })}
                </span>
              </div>
            )}
            <ul className="mt-4 space-y-2">
              {pairs.map((p) => {
                const id = `${p.winner}-${p.loser}-${p.kind}`;
                const isOpen = expanded === id;
                return (
                  <li key={id}>
                    <Panel className="p-0!">
                      <div className="flex items-center gap-3 px-4 py-3">
                        <IconButton
                          label={t("conflicts.action.showFiles")}
                          tone="dim"
                          aria-expanded={isOpen}
                          onClick={() => setExpanded(isOpen ? null : id)}
                        >
                          <ChevronRight size={16} className={`transition-transform ${isOpen ? "rotate-90" : ""}`} />
                        </IconButton>
                        <div className="min-w-0 flex-1 type-ui-body">
                          <TextButton onClick={() => open(p.winner)} tone="ok">
                            {nameOf(p.winner)}
                          </TextButton>
                          <span className="type-mono-keycap-metadata text-text-tertiary"> #{prio(p.winner)}</span>
                          <span className="text-text-secondary"> {t("conflicts.overrides")} </span>
                          <TextButton onClick={() => open(p.loser)} tone="danger">
                            {nameOf(p.loser)}
                          </TextButton>
                          <span className="type-mono-keycap-metadata text-text-tertiary"> #{prio(p.loser)}</span>
                          <div className="mt-0.5 type-ui-caption text-text-tertiary">
                            {p.kind === "asset" ? tp("conflicts.filesInPaks", p.count) : tp("conflicts.filesInGameFolder", p.count)}
                          </div>
                        </div>
                        <Button size="sm" variant="ghost" icon={<ArrowRightLeft size={14} />} onClick={() => swap(p)} disabled={p.winner === "__overwrite__" || p.loser === "__overwrite__"} title={t("conflicts.swap.title")}>
                          {t("conflicts.swap")}
                        </Button>
                      </div>
                      {isOpen && (
                        <div className="max-h-80 overflow-y-auto border-t border-border-subtle px-5 py-3">
                          {p.items.map((it) => (
                            <div key={it} className="truncate type-mono-code-path text-text-secondary" title={it}>
                              {it}
                            </div>
                          ))}
                          {p.count > p.items.length && (
                            <div className="mt-1 type-ui-caption text-text-tertiary">{t("conflicts.more", { count: p.count - p.items.length })}</div>
                          )}
                        </div>
                      )}
                    </Panel>
                  </li>
                );
              })}
            </ul>

            {report.errors.length > 0 && (
              <div className="mt-10">
                <SectionTitle>{t("conflicts.errors.title")}</SectionTitle>
                <ul className="space-y-1.5">
                  {report.errors.map((e, i) => (
                    <li key={i}>
                      <Panel className="px-4! py-2.5!">
                        <span className="type-ui-label-strong">{nameOf(e.modId)}</span>
                        <span className="ml-2 type-mono-code-path text-text-secondary">{e.file}</span>
                        <div className="mt-0.5 type-ui-caption text-danger">{e.error}</div>
                      </Panel>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
