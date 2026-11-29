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

  const launch = async (tool: Tool) => {
    const next = await run(() => api.runTool(tool.id), { busy: t("common.state.startingTool") });
    if (next) setState(next);
  };

  const remove = async (tool: Tool) => {
    if (!(await confirmDialog(t("tools.confirm.remove", { name: tool.name }), t("common.action.remove")))) return;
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
      { success: t("tools.toast.saved") },
    );
    if (s) {
      setState(s);
      setDraft(null);
    }
  };

  const chooseFile = async () => {
    const path = await openDialog({
      multiple: false,
      filters: [{ name: t("tools.filter.programs"), extensions: ["exe", "bat", "cmd", "sh"] }],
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
            <h1 className="font-display text-3xl font-semibold tracking-wide">{t("shell.nav.externalTools")}</h1>
            <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">{t("tools.description")}</p>
            <p className="mt-1 max-w-2xl text-[13px] leading-relaxed text-muted">{t("tools.warning")}</p>
          </div>
          <Button variant="primary" icon={<Plus size={16} />} onClick={() => setDraft({ ...EMPTY })}>
            {t("tools.add")}
          </Button>
        </div>

        <div className="mt-4 flex items-start gap-2 rounded-md border border-line bg-panel px-4 py-3 text-xs leading-relaxed text-muted">
          <Info size={15} className="mt-0.5 shrink-0 text-dim" />
          {t("tools.supportHint")}
        </div>

        {tools.length === 0 ? (
          <Empty icon={<Wrench size={44} />} title={t("tools.empty.title")}>
            {t("tools.empty.body")}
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
                <Button
                  size="sm"
                  icon={<Play size={14} />}
                  onClick={() => launch(tool)}
                  disabled={state.run.kind !== "none"}
                  title={state.run.kind !== "none" ? t("tools.runWhileBusy") : undefined}
                >
                  {t("tools.run")}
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
            title={draft.id ? t("tools.edit") : t("tools.add")}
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
              <Field label={t("common.label.name")} hint={t("tools.field.nameHint")}>
                <Input
                  autoFocus
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  placeholder={t("common.label.name")}
                />
              </Field>
              <Field label={t("tools.field.program")}>
                <div className="flex gap-2">
                  <Input
                    className="font-mono"
                    value={draft.path}
                    onChange={(e) => setDraft({ ...draft, path: e.target.value })}
                    placeholder={t("tools.field.programPlaceholder")}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={chooseFile}>
                    {t("common.action.chooseFile")}
                  </Button>
                </div>
              </Field>
              <Field label={t("tools.field.args")}>
                <Input
                  className="font-mono"
                  value={draft.args}
                  onChange={(e) => setDraft({ ...draft, args: e.target.value })}
                  placeholder={t("tools.field.argsPlaceholder")}
                />
              </Field>
              <Field label={t("tools.field.workDir")} hint={t("tools.field.workDirHint")}>
                <div className="flex gap-2">
                  <Input
                    className="font-mono"
                    value={draft.workDir ?? ""}
                    onChange={(e) => setDraft({ ...draft, workDir: e.target.value })}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={chooseWorkDir}>
                    {t("common.action.chooseFolder")}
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
