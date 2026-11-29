import { useMemo, useState } from "react";
import { Archive, Eraser, FileArchive, Merge } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Empty, Input, confirmDialog } from "../components/ui";
import { t } from "../i18n";

export function OverwritePage() {
  const { state, run, setState, toast } = useStore();
  const [name, setName] = useState("");
  const [modId, setModId] = useState("");
  const files = state?.overwrite ?? [];
  const mods = useMemo(
    () => (state?.mods ?? []).filter((m) => m.enabled).slice().sort((a, b) => a.name.localeCompare(b.name)),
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
      <div className="flex items-center justify-between border-b border-line px-6 py-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-wide">{t("overwrite.page.title")}</h1>
          <p className="mt-1 max-w-3xl text-sm text-muted">
            {t("overwrite.page.description")}
          </p>
          <p className="mt-1 max-w-3xl text-xs leading-relaxed text-dim">{t("overwrite.page.precedence")}</p>
        </div>
        <span className="font-mono text-sm text-dim">{files.length}</span>
      </div>

      <div className="grid gap-4 border-b border-line px-6 py-4 lg:grid-cols-2">
        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium">
            <Archive size={16} className="text-accent" />
            {t("overwrite.create.title")}
          </div>
          <div className="flex gap-2">
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder={t("overwrite.create.namePlaceholder")} />
            <Button variant="primary" disabled={!name.trim() || files.length === 0} onClick={createMod}>
              {t("common.action.create")}
            </Button>
          </div>
        </div>

        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium">
            <Merge size={16} className="text-accent" />
            {t("overwrite.sync.title")}
          </div>
          <div className="flex gap-2">
            <select
              value={selected}
              onChange={(e) => setModId(e.target.value)}
              className="h-9 min-w-0 flex-1 rounded-md border border-line-strong bg-raised px-2 text-sm"
            >
              {mods.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name}
                </option>
              ))}
            </select>
            <Button disabled={!selected || files.length === 0} onClick={sync}>
              {t("common.action.sync")}
            </Button>
          </div>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {files.length === 0 ? (
          <Empty icon={<FileArchive size={40} />} title={t("overwrite.empty.title")}>
            {t("overwrite.empty.description")}
          </Empty>
        ) : (
          <ul className="divide-y divide-line rounded-lg border border-line bg-panel">
            {files.map((file) => (
              <li key={file} className="flex items-center gap-3 px-4 py-2.5 font-mono text-xs">
                <FileArchive size={14} className="shrink-0 text-dim" />
                <span className="min-w-0 flex-1 truncate" title={file}>
                  {file}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="flex justify-end border-t border-line px-6 py-3">
        <Button variant="ghost" disabled={files.length === 0} onClick={clear}>
          <Eraser size={15} /> {t("overwrite.clear.button")}
        </Button>
      </div>
    </div>
  );
}
