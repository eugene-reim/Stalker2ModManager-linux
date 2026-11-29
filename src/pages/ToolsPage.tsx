import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Info, Pencil, Play, Plus, Trash2, Wrench } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Empty, Field, IconButton, Input, Modal, confirmDialog } from "../components/ui";
import type { Tool } from "../types";
import { t } from "../i18n";

const EMPTY: Tool = { id: "", name: "", path: "", args: "", workDir: null };

export function ToolsPage() {
  const { state, run, setState } = useStore();
  const [draft, setDraft] = useState<Tool | null>(null);

  if (!state) return null;
  const tools = state.externalTools;

  const launch = (tool: Tool) => run(() => api.launchTool(tool.id), { success: t("Tool gestartet: {name}", { name: tool.name }) });

  const remove = async (tool: Tool) => {
    if (!(await confirmDialog(t("„{name}“ entfernen?", { name: tool.name }), t("common.action.remove")))) return;
    const s = await run(() => api.removeTool(tool.id));
    if (s) setState(s);
  };

  const save = async () => {
    if (!draft || !draft.path.trim()) return;
    const s = await run(
      () =>
        api.saveTool({
          id: draft.id,
          name: draft.name.trim(),
          path: draft.path.trim(),
          args: draft.args,
          workDir: draft.workDir?.trim() || null,
        }),
      { success: t("Tool gespeichert.") },
    );
    if (s) {
      setState(s);
      setDraft(null);
    }
  };

  const chooseFile = async () => {
    const path = await openDialog({
      multiple: false,
      filters: [{ name: t("Programme"), extensions: ["exe", "bat", "cmd", "sh"] }],
    });
    if (typeof path === "string" && draft) setDraft({ ...draft, path });
  };

  const chooseWorkDir = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string" && draft) setDraft({ ...draft, workDir: dir });
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-7">
        <div className="flex items-start gap-4">
          <div className="min-w-0 flex-1">
            <h1 className="font-display text-3xl font-semibold tracking-wide">{t("Externe Tools")}</h1>
            <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">
              {t("Füge .exe-, .bat-, .cmd- oder .sh-Programme hinzu und starte sie im selben Wine-Präfix wie das Spiel.")}
            </p>
            <p className="mt-1 max-w-2xl text-[13px] leading-relaxed text-muted">
              {t("S2MM führt die Datei aus, ohne ihren Inhalt zu prüfen. Füge nur vertrauenswürdige Programme hinzu.")}
            </p>
          </div>
          <Button variant="primary" icon={<Plus size={16} />} onClick={() => setDraft({ ...EMPTY })}>
            {t("Tool hinzufügen")}
          </Button>
        </div>

        <div className="mt-4 flex items-start gap-2 rounded-md border border-line bg-panel px-4 py-3 text-xs leading-relaxed text-muted">
          <Info size={15} className="mt-0.5 shrink-0 text-dim" />
          {t("Aktuell werden Windows und Lutris unterstützt; Steam Proton folgt später.")}
        </div>

        {tools.length === 0 ? (
          <Empty icon={<Wrench size={44} />} title={t("Noch keine Tools")}>
            {t("Füge ein Programm hinzu, um es direkt aus S2MM im Spiel-Präfix zu starten.")}
          </Empty>
        ) : (
          <div className="mt-6 divide-y divide-line rounded-lg border border-line bg-panel">
            {tools.map((tool) => (
              <div key={tool.id} className="flex items-center gap-3 px-4 py-3">
                <Wrench size={18} className="shrink-0 text-dim" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-medium">{tool.name}</div>
                  <div className="truncate font-mono text-[11px] text-dim" title={tool.path}>
                    {tool.path}
                  </div>
                  {tool.args && <div className="mt-0.5 truncate font-mono text-[11px] text-muted">{tool.args}</div>}
                </div>
                <Button size="sm" icon={<Play size={14} />} onClick={() => launch(tool)}>
                  {t("Ausführen")}
                </Button>
                <IconButton label={t("common.action.edit")} onClick={() => setDraft(tool)}>
                  <Pencil size={15} />
                </IconButton>
                <IconButton label={t("common.action.remove")} onClick={() => remove(tool)}>
                  <Trash2 size={15} />
                </IconButton>
              </div>
            ))}
          </div>
        )}

        {draft && (
          <Modal
            title={draft.id ? t("Tool bearbeiten") : t("Tool hinzufügen")}
            onClose={() => setDraft(null)}
            width="max-w-xl"
            footer={
              <>
                <Button variant="ghost" onClick={() => setDraft(null)}>
                  {t("common.action.cancel")}
                </Button>
                <Button variant="primary" onClick={save} disabled={!draft.path.trim()}>
                  {t("common.action.save")}
                </Button>
              </>
            }
          >
            <div className="space-y-4">
              <Field label={t("Name")} hint={t("Optional; leer lassen, dann übernimmt S2MM den Dateinamen.")}>
                <Input
                  autoFocus
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  placeholder={t("Name")}
                />
              </Field>
              <Field label={t("Programmdatei")}>
                <div className="flex gap-2">
                  <Input
                    className="font-mono"
                    value={draft.path}
                    onChange={(e) => setDraft({ ...draft, path: e.target.value })}
                    placeholder={t("Pfad zur .exe, .bat, .cmd oder .sh")}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={chooseFile}>
                    {t("Datei wählen")}
                  </Button>
                </div>
              </Field>
              <Field label={t("Argumente")}>
                <Input
                  className="font-mono"
                  value={draft.args}
                  onChange={(e) => setDraft({ ...draft, args: e.target.value })}
                  placeholder={t('Optional, z. B. -foo "bar baz"')}
                />
              </Field>
              <Field label={t("Arbeitsordner")} hint={t("Optional; standardmäßig der Ordner der Programmdatei.")}>
                <div className="flex gap-2">
                  <Input
                    className="font-mono"
                    value={draft.workDir ?? ""}
                    onChange={(e) => setDraft({ ...draft, workDir: e.target.value })}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={chooseWorkDir}>
                    {t("Ordner wählen")}
                  </Button>
                </div>
              </Field>
            </div>
          </Modal>
        )}
      </div>
    </div>
  );
}
