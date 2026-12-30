import { useMemo, useState } from "react";
import { Archive, Eraser, FileArchive, Merge } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Empty, Input, PageHeader, Panel } from "../components/ui";
import { confirmDialog } from "../components/ConfirmDialog";
import { Select } from "../components/Select";
import { t } from "../i18n";

export function OverwritePage() {
  const { state, run, setState, toast } = useStore();
  const [name, setName] = useState("");
  const [modId, setModId] = useState("");
  const files = state?.overwrite ?? [];
  const mods = useMemo(
    () =>
      (state?.mods ?? [])
        .filter((m) => m.enabled)
        .slice()
        .sort((a, b) => a.name.localeCompare(b.name)),
    [state?.mods],
  );
  const selected = modId || mods[0]?.id || "";

  const createMod = async () => {
    if (!name.trim()) return;
    const s = await run(() => api.overwriteCreateMod(name.trim()), { busy: t("overwrite.busy.creating") });
    if (!s) return;
    setState(s);
    setName("");
    toast("success", t("overwrite.toast.created"));
  };

  const sync = async () => {
    if (!selected) return;
    const mod = mods.find((m) => m.id === selected);
    const s = await run(() => api.overwriteSync(selected), { busy: t("overwrite.busy.syncing") });
    if (!s) return;
    setState(s);
    toast("success", t("overwrite.toast.synced", { name: mod?.name ?? selected }));
  };

  const clear = async () => {
    if (!(await confirmDialog(t("overwrite.clear.confirm"), t("common.action.clear")))) return;
    const s = await run(() => api.overwriteClear(), { busy: t("overwrite.busy.clearing") });
    if (!s) return;
    setState(s);
    toast("success", t("overwrite.toast.cleared"));
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between border-b border-border-subtle px-6 py-4">
        <div className="min-w-0 flex-1 [&>header]:mb-0">
          <PageHeader
            title={t("overwrite.page.title")}
            description={
              <span className="block max-w-3xl">
                <span className="block">{t("overwrite.page.description")}</span>
                <span className="mt-1 block type-ui-caption text-text-tertiary">{t("overwrite.page.precedence")}</span>
              </span>
            }
          />
        </div>
        <span className="type-mono-keycap-metadata text-text-tertiary">{files.length}</span>
      </div>

      <div className="grid gap-4 border-b border-border-subtle px-6 py-4 lg:grid-cols-2">
        <Panel>
          <div className="mb-2 flex items-center gap-2 type-ui-label-strong">
            <Archive size={16} className="text-accent" />
            {t("overwrite.create.title")}
          </div>
          <div className="flex gap-2">
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder={t("overwrite.create.namePlaceholder")} />
            <Button variant="primary" disabled={!name.trim() || files.length === 0} onClick={createMod}>
              {t("common.action.create")}
            </Button>
          </div>
        </Panel>

        <Panel>
          <div className="mb-2 flex items-center gap-2 type-ui-label-strong">
            <Merge size={16} className="text-accent" />
            {t("overwrite.sync.title")}
          </div>
          <div className="flex gap-2">
            <Select
              align="start"
              className="min-w-0"
              ariaLabel={t("overwrite.sync.title")}
              value={selected}
              onChange={setModId}
              options={mods.map((m) => ({ value: m.id, label: m.name }))}
            />
            <Button disabled={!selected || files.length === 0} onClick={sync}>
              {t("common.action.sync")}
            </Button>
          </div>
        </Panel>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {files.length === 0 ? (
          <Empty icon={<FileArchive size={40} />} title={t("overwrite.empty.title")}>
            {t("overwrite.empty.description")}
          </Empty>
        ) : (
          <Panel className="p-0!">
            <ul className="divide-y divide-border-subtle">
              {files.map((file) => (
                <li key={file} className="flex items-center gap-3 px-4 py-2.5 type-mono-code-path">
                  <FileArchive size={14} className="shrink-0 text-text-tertiary" />
                  <span className="min-w-0 flex-1 truncate" title={file}>
                    {file}
                  </span>
                </li>
              ))}
            </ul>
          </Panel>
        )}
      </div>

      <div className="flex justify-end border-t border-border-subtle px-6 py-3">
        <Button variant="ghost" disabled={files.length === 0} onClick={clear}>
          <Eraser size={15} /> {t("overwrite.clear.button")}
        </Button>
      </div>
    </div>
  );
}
