import { useCallback, useEffect, useId, useMemo, useState, type ReactNode } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, FolderOpen, Plus, Trash2 } from "lucide-react";
import { api, errorText } from "../api";
import { useStore } from "../store";
import { Button, CardButton, Checkbox, Field, IconButton, Input, LaunchTargetIcon, Modal, Panel } from "./ui";
import { confirmDialog } from "./ConfirmDialog";
import { t } from "../i18n";
import {
  addToolDraft,
  cleanDraft,
  emptyToolDraft,
  initialDraft,
  isDraftDirty,
  moveToolDraft,
  removeToolDraft,
  saveFailureNotice,
  toolLabel,
  updateGameDraft,
  updateToolDraft,
} from "./launch-settings-draft.mjs";

let toolIdSequence = 0;

function newToolId() {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") return crypto.randomUUID();
  toolIdSequence += 1;
  return `tool-${Date.now()}-${toolIdSequence}`;
}

function ProgramRow({
  icon,
  label,
  title,
  selected,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  title?: string;
  selected: boolean;
  onClick: () => void;
}) {
  return (
    <CardButton
      aria-current={selected ? "true" : undefined}
      title={title}
      onClick={onClick}
      className={`flex h-[var(--height-control-md)] w-full items-center gap-2 rounded-md! border-transparent! px-2.5! py-0! ${
        selected
          ? "bg-accent-soft! enabled:hover:bg-accent-soft!"
          : "bg-transparent! enabled:hover:bg-overlay-hover!"
      }`}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate type-ui-body">{label}</span>
    </CardButton>
  );
}

export function LaunchSettingsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { state, setState, toast, setPage } = useStore();
  const descriptionId = useId();
  const [draft, setDraft] = useState(() => (open && state ? initialDraft(state) : null));
  const [selected, setSelected] = useState("game");
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [saveError, setSaveError] = useState<{ message: string; showProfileAction: boolean } | null>(null);
  const [saving, setSaving] = useState(false);

  const loadIcons = useCallback(async () => {
    try {
      setIcons(await api.launchIcons());
    } catch {
      setIcons({});
    }
  }, []);

  useEffect(() => {
    if (!open) {
      setDraft(null);
      setSelected("game");
      setIcons((current) => (Object.keys(current).length ? {} : current));
      setSaveError(null);
      setSaving(false);
      return;
    }
    if (!draft && state) {
      setDraft(initialDraft(state));
      setSelected("game");
      setSaveError(null);
    }
  }, [open, state, draft]);

  useEffect(() => {
    if (open) void loadIcons();
  }, [open, loadIcons]);

  const savedDraft = useMemo(() => (state ? initialDraft(state) : null), [state]);
  const dirty = draft ? isDraftDirty(draft, savedDraft) : false;

  if (!open || !state || !draft) return null;

  const selectedToolIndex = selected === "game" ? -1 : draft.tools.findIndex((tool) => tool.id === selected);
  const selectedTool = selectedToolIndex >= 0 ? draft.tools[selectedToolIndex] : null;
  const gameSelected = selected === "game" || !selectedTool;
  const fieldName = gameSelected ? draft.game.name : selectedTool.name;
  const fieldProgram = gameSelected ? draft.game.exe : selectedTool.path;
  const fieldWorkDir = (gameSelected ? draft.game.workDir : selectedTool.workDir) ?? "";
  const fieldArgs = gameSelected ? draft.game.args : selectedTool.args;
  const fieldHidden = gameSelected ? draft.game.hidden : selectedTool.hidden;
  const canRemove = selectedToolIndex >= 0;
  const canMoveUp = selectedToolIndex > 0;
  const canMoveDown = selectedToolIndex >= 0 && selectedToolIndex < draft.tools.length - 1;

  const updateSelected = (patch: {
    name?: string;
    program?: string;
    workDir?: string;
    args?: string;
    hidden?: boolean;
  }) => {
    setSaveError(null);
    setDraft((current) => {
      if (!current) return current;
      const { program, ...rest } = patch;
      if (selected === "game") {
        return updateGameDraft(current, program === undefined ? rest : { ...rest, exe: program });
      }
      return updateToolDraft(current, selected, program === undefined ? rest : { ...rest, path: program });
    });
  };

  const addTool = () => {
    const tool = emptyToolDraft(newToolId());
    setDraft(addToolDraft(draft, tool));
    setSelected(tool.id);
    setSaveError(null);
  };

  const removeSelected = async () => {
    if (!selectedTool) return;
    const name = toolLabel(selectedTool) || t("launch.dialog.newProgram");
    if (!(await confirmDialog(t("tools.confirm.remove", { name }), t("common.action.remove")))) return;
    const next = removeToolDraft(draft, selectedTool.id);
    setDraft(next);
    const fallback = next.tools[Math.min(selectedToolIndex, next.tools.length - 1)];
    setSelected(fallback?.id ?? "game");
    setSaveError(null);
  };

  const moveSelected = (delta: number) => {
    if (!selectedTool) return;
    setDraft(moveToolDraft(draft, selectedTool.id, delta));
    setSaveError(null);
  };

  const chooseProgram = async () => {
    const extensions = gameSelected ? ["exe"] : ["exe", "bat", "cmd", "sh"];
    const path = await openDialog({
      multiple: false,
      defaultPath: gameSelected ? (state.game?.path ?? undefined) : undefined,
      filters: [{ name: t("tools.filter.programs"), extensions }],
    });
    if (typeof path === "string") updateSelected({ program: path });
  };

  const chooseWorkDir = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") updateSelected({ workDir: dir });
  };

  const apply = async () => {
    if (saving) return;
    setSaving(true);
    setSaveError(null);
    try {
      const next = await api.saveLaunchTargets(cleanDraft(draft));
      setState(next);
      const nextDraft = initialDraft(next);
      setDraft(nextDraft);
      setSelected((current) =>
        current === "game" || nextDraft.tools.some((tool) => tool.id === current) ? current : "game",
      );
      void loadIcons();
    } catch (e) {
      const message = errorText(e);
      setSaveError(saveFailureNotice(state, message));
      toast("error", message);
    } finally {
      setSaving(false);
    }
  };

  const cancel = () => {
    if (!saving) onClose();
  };

  const openProfileSettings = async () => {
    if (saving) return;
    if (dirty && !(await confirmDialog(t("launch.dialog.confirmDiscard"), t("common.action.discard")))) return;
    onClose();
    setPage("settings");
    requestAnimationFrame(() => document.getElementById("launch-settings")?.scrollIntoView());
  };

  const primaryClick = () => {
    if (dirty) void apply();
    else onClose();
  };

  return (
    <Modal
      title={t("launch.dialog.title")}
      onClose={cancel}
      width="max-w-5xl"
      hideClose
      describedBy={descriptionId}
      bodyClassName="overflow-hidden"
      footer={
        <>
          <Button variant="secondary" onClick={cancel} disabled={saving}>
            {t("common.action.cancel")}
          </Button>
          <Button
            variant="primary"
            className="w-[calc(var(--space-48)_*_2_+_var(--space-16))]"
            onClick={primaryClick}
            disabled={saving}
          >
            {dirty ? t("launch.dialog.apply") : t("common.action.ok")}
          </Button>
        </>
      }
    >
      <div className="launch-dialog-body flex min-h-0 flex-col gap-4">
        <p id={descriptionId} className="type-ui-body text-text-secondary">
          {t("launch.dialog.description")}
        </p>
        {saveError && (
          <div
            role="alert"
            className="rounded-md border border-danger/30 bg-danger-soft px-3 py-2 type-ui-body text-text-primary"
          >
            <p className="whitespace-pre-line">{saveError.message}</p>
            {saveError.showProfileAction && (
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <span className="type-ui-caption text-text-secondary">{t("launch.dialog.profileSettingsHint")}</span>
                <Button size="sm" onClick={() => void openProfileSettings()}>
                  {t("launch.dialog.openProfileSettings")}
                </Button>
              </div>
            )}
          </div>
        )}
        <div className="launch-dialog-layout min-h-0 flex-1 gap-5">
          <Panel className="flex min-h-0 flex-col overflow-hidden p-0!">
            <div className="flex items-center justify-between gap-2 border-b border-border-subtle px-3 py-2">
              <h3 className="type-ui-label-strong text-text-primary">{t("launch.dialog.programs")}</h3>
              <div className="flex items-center gap-1">
                <IconButton label={t("launch.dialog.addProgram")} onClick={addTool}>
                  <Plus size={15} />
                </IconButton>
                <IconButton
                  label={t("launch.dialog.removeProgram")}
                  onClick={() => void removeSelected()}
                  disabled={!canRemove}
                >
                  <Trash2 size={15} />
                </IconButton>
                <IconButton
                  label={t("launch.dialog.moveUp")}
                  onClick={() => moveSelected(-1)}
                  disabled={!canMoveUp}
                >
                  <ArrowUp size={15} />
                </IconButton>
                <IconButton
                  label={t("launch.dialog.moveDown")}
                  onClick={() => moveSelected(1)}
                  disabled={!canMoveDown}
                >
                  <ArrowDown size={15} />
                </IconButton>
              </div>
            </div>
            <div className="min-h-0 flex-1 space-y-1 overflow-y-auto p-2">
              <ProgramRow
                icon={<LaunchTargetIcon src={icons.game} />}
                label={draft.game.name.trim() || t("setup.gameName")}
                title={draft.game.exe || undefined}
                selected={gameSelected}
                onClick={() => setSelected("game")}
              />
              {draft.tools.map((tool) => (
                <ProgramRow
                  key={tool.id}
                  icon={<LaunchTargetIcon src={icons[tool.id]} />}
                  label={toolLabel(tool) || t("launch.dialog.newProgram")}
                  title={tool.path || undefined}
                  selected={selected === tool.id}
                  onClick={() => setSelected(tool.id)}
                />
              ))}
            </div>
          </Panel>

          <div className="min-h-0 overflow-y-auto pr-1">
            <div className="space-y-4">
              <Field label={t("launch.dialog.name")}>
                <Input
                  value={fieldName}
                  onChange={(e) => updateSelected({ name: e.target.value })}
                  placeholder={gameSelected ? t("setup.gameName") : t("tools.field.nameHint")}
                />
              </Field>
              <Field label={t("tools.field.program")}>
                <div className="flex gap-2">
                  <Input
                    className="min-w-0 flex-1 font-mono"
                    value={fieldProgram}
                    onChange={(e) => updateSelected({ program: e.target.value })}
                    placeholder={gameSelected ? "Stalker2.exe" : t("tools.field.programPlaceholder")}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={() => void chooseProgram()}>
                    {t("common.action.chooseFile")}
                  </Button>
                </div>
              </Field>
              <Field label={t("tools.field.workDir")} hint={t("launch.dialog.workDirHint")}>
                <div className="flex gap-2">
                  <Input
                    className="min-w-0 flex-1 font-mono"
                    value={fieldWorkDir}
                    onChange={(e) => updateSelected({ workDir: e.target.value })}
                  />
                  <Button icon={<FolderOpen size={15} />} onClick={() => void chooseWorkDir()}>
                    {t("common.action.chooseFolder")}
                  </Button>
                </div>
              </Field>
              <Field label={t("tools.field.args")}>
                <Input
                  className="font-mono"
                  value={fieldArgs}
                  onChange={(e) => updateSelected({ args: e.target.value })}
                  placeholder={t("tools.field.argsPlaceholder")}
                />
              </Field>
              <span
                className="flex w-fit cursor-pointer items-center gap-2 type-ui-body text-text-primary"
                onClick={() => updateSelected({ hidden: !fieldHidden })}
              >
                <Checkbox
                  checked={fieldHidden}
                  onChange={(hidden) => updateSelected({ hidden })}
                  label={t("launch.dialog.hidden")}
                />
                <span>{t("launch.dialog.hidden")}</span>
              </span>
            </div>
          </div>
        </div>
      </div>
    </Modal>
  );
}
