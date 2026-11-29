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
    const s = await run(() => api.overwriteCreateMod(name.trim()), { busy: t("Mod wird erstellt …") });
    if (!s) return;
    setState(s);
    setName("");
    toast("success", t("Mod aus Overwrite erstellt."));
  };

  const sync = async () => {
    if (!selected) return;
    const mod = mods.find((m) => m.id === selected);
    const s = await run(() => api.overwriteSync(selected), { busy: t("Wird synchronisiert …") });
    if (!s) return;
    setState(s);
    toast("success", t("Alle Dateien aus Overwrite in „{name}“ übernommen.", { name: mod?.name ?? selected }));
  };

  const clear = async () => {
    if (!(await confirmDialog(t("Overwrite wirklich leeren? Die Dateien werden gelöscht."), t("Leeren")))) return;
    const s = await run(() => api.overwriteClear(), { busy: t("Overwrite wird geleert …") });
    if (!s) return;
    setState(s);
    toast("success", t("Overwrite geleert."));
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between border-b border-line px-6 py-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-wide">Overwrite</h1>
          <p className="mt-1 max-w-3xl text-sm text-muted">
            {t(
              "Dateien, die Spiel oder Tools außerhalb der Mods geschrieben haben. Erstelle daraus einen Mod oder synchronisiere sie in einen bestehenden Mod.",
            )}
          </p>
        </div>
        <span className="font-mono text-sm text-dim">{files.length}</span>
      </div>

      <div className="grid gap-4 border-b border-line px-6 py-4 lg:grid-cols-2">
        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium">
            <Archive size={16} className="text-accent" />
            {t("Mod aus Overwrite erstellen")}
          </div>
          <div className="flex gap-2">
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder={t("Name des neuen Mods")} />
            <Button variant="primary" disabled={!name.trim() || files.length === 0} onClick={createMod}>
              {t("common.action.create")}
            </Button>
          </div>
        </div>

        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="mb-2 flex items-center gap-2 text-sm font-medium">
            <Merge size={16} className="text-accent" />
            {t("In bestehenden Mod synchronisieren")}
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
              {t("Synchronisieren")}
            </Button>
          </div>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {files.length === 0 ? (
          <Empty icon={<FileArchive size={40} />} title={t("Overwrite ist leer")}>
            {t("Sobald Spiel oder Tools Dateien außerhalb der Mods schreiben, erscheinen sie hier.")}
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
          <Eraser size={15} /> {t("Overwrite leeren")}
        </Button>
      </div>
    </div>
  );
}
